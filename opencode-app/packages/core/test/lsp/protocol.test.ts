import { describe, expect, test } from "bun:test"
import { LspProtocol } from "@axcode/core/lsp/protocol"

const frame = (body: string, header = `Content-Length: ${new TextEncoder().encode(body).byteLength}\r\n\r\n`) =>
  new TextEncoder().encode(header + body)

describe("LspProtocol", () => {
  test("encodes and frames a request", () => {
    const framer = LspProtocol.createFramer()
    const request = { jsonrpc: "2.0" as const, id: 1, method: "initialize", params: { rootUri: null } }
    const messages = framer.push(LspProtocol.encodeMessage(request))
    expect(messages).toEqual([request])
    expect(framer.buffered()).toBe(0)
  })

  test("reassembles byte-by-byte chunks", () => {
    const framer = LspProtocol.createFramer()
    const bytes = frame('{"jsonrpc":"2.0","method":"initialized","params":{}}')
    const collected: LspProtocol.JsonRpcMessage[] = []
    for (let index = 0; index < bytes.byteLength; index++) {
      collected.push(...framer.push(bytes.subarray(index, index + 1)))
    }
    expect(collected).toEqual([{ jsonrpc: "2.0", method: "initialized", params: {} }])
    expect(framer.buffered()).toBe(0)
  })

  test("returns multiple messages from one chunk and keeps trailing partial data", () => {
    const framer = LspProtocol.createFramer()
    const first = '{"jsonrpc":"2.0","id":1,"result":null}'
    const second = '{"jsonrpc":"2.0","method":"window/logMessage","params":{"type":3,"message":"hi"}}'
    const third = '{"jsonrpc":"2.0","id":2,"result":{}}'
    const chunk = new TextEncoder().encode(
      `Content-Length: ${first.length}\r\n\r\n${first}Content-Length: ${second.length}\r\n\r\n${second}Content-Length: ${third.length}\r\n\r\n${third.slice(0, 5)}`,
    )
    const messages = framer.push(chunk)
    expect(messages).toEqual([
      { jsonrpc: "2.0", id: 1, result: null },
      { jsonrpc: "2.0", method: "window/logMessage", params: { type: 3, message: "hi" } },
    ])
    expect(framer.buffered()).toBe(27)
    expect(framer.push(new TextEncoder().encode(third.slice(5)))).toEqual([{ jsonrpc: "2.0", id: 2, result: {} }])
  })

  test("accepts LF header endings and extra headers", () => {
    const framer = LspProtocol.createFramer()
    const body = '{"jsonrpc":"2.0","id":"a","result":1}'
    const bytes = new TextEncoder().encode(
      `Content-Type: application/vscode-jsonrpc\nContent-Length: ${body.length}\n\n${body}`,
    )
    expect(framer.push(bytes)).toEqual([{ jsonrpc: "2.0", id: "a", result: 1 }])
  })

  test("rejects malformed headers and missing or invalid content length", () => {
    expect(() => LspProtocol.createFramer().push(frame("{}", "BadHeader\r\n\r\n"))).toThrow(
      LspProtocol.ProtocolError,
    )
    expect(() => LspProtocol.createFramer().push(frame("{}", "Content-Length: nope\r\n\r\n"))).toThrow(
      LspProtocol.ProtocolError,
    )
    expect(() =>
      LspProtocol.createFramer().push(frame("{}", "Content-Length: 4\r\nContent-Length: 5\r\n\r\n")),
    ).toThrow(LspProtocol.ProtocolError)
    expect(() => LspProtocol.createFramer().push(frame("{}", "Content-Type: json\r\n\r\n"))).toThrow(
      LspProtocol.ProtocolError,
    )
  })

  test("enforces header and frame limits", () => {
    const headerFramer = LspProtocol.createFramer({ maxHeaderBytes: 32, maxFrameBytes: 16 })
    expect(() => headerFramer.push(new TextEncoder().encode("X-Verbose: " + "a".repeat(64)))).toThrow(
      LspProtocol.ProtocolError,
    )
    const frameFramer = LspProtocol.createFramer({ maxHeaderBytes: 128, maxFrameBytes: 16 })
    expect(() => frameFramer.push(frame('{"jsonrpc":"2.0","method":"work","params":{"a":"more than sixteen"}}'))).toThrow(
      LspProtocol.ProtocolError,
    )
  })

  test("rejects invalid bodies and non-object or malformed JSON-RPC payloads", () => {
    const bad = (body: string) => () => LspProtocol.createFramer().push(frame(body))
    expect(bad("{")).toThrow(LspProtocol.ProtocolError)
    expect(bad("null")).toThrow(LspProtocol.ProtocolError)
    expect(bad("[]")).toThrow(LspProtocol.ProtocolError)
    expect(bad("{}")).toThrow(LspProtocol.ProtocolError)
    expect(bad('{"jsonrpc":"1.0","method":"x"}')).toThrow(LspProtocol.ProtocolError)
    expect(bad('{"jsonrpc":"2.0","id":true,"method":"x"}')).toThrow(LspProtocol.ProtocolError)
    expect(bad('{"jsonrpc":"2.0","id":1,"error":{"code":"x"}}')).toThrow(LspProtocol.ProtocolError)
  })

  test("rejects invalid UTF-8 in a body", () => {
    const bytes = new Uint8Array([...new TextEncoder().encode("Content-Length: 2\r\n\r\n"), 0xff, 0xfe])
    expect(() => LspProtocol.createFramer().push(bytes)).toThrow(LspProtocol.ProtocolError)
  })
})
