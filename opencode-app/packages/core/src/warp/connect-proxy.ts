import { connect, createServer, type Socket } from "node:net"

export type ConnectProxy = { port: number; close: () => Promise<void> }

/** A SOCKS5 handshake through a live tunnel finishes in milliseconds; this bounds one that stalls. */
const HANDSHAKE_MS = 20_000
/** A client that never finishes its CONNECT line is not a model request. */
const HEADER_MS = 30_000

/**
 * SOCKS5 through a slot's listener. The HTTP side reuses the same WARP session instead of opening a
 * second one that could land on another PoP and report a different exit.
 *
 * Every stage of the handshake keeps an error, close and timeout handler. The tunnel can accept the
 * greeting and then stall inside WireGuard, and a socket that loses its handlers there leaves Bun's
 * fetch waiting on a promise that never settles: the request hangs for the full model timeout while
 * the slot still reads "ready".
 */
function socks5Connect(socksPort: number, host: string, port: number): Promise<{ socket: Socket; extra: Buffer }> {
  return new Promise((resolve, reject) => {
    const socket = connect({ host: "127.0.0.1", port: socksPort })
    let settled = false
    let stage = 0
    let reply = Buffer.alloc(0)
    const cleanup = () => {
      socket.removeListener("error", fail)
      socket.removeListener("close", closed)
      socket.setTimeout(0)
    }
    const fail = (error: Error) => {
      if (settled) return
      settled = true
      socket.destroy()
      reject(error)
    }
    const closed = () => fail(new Error("SOCKS5 closed during the handshake."))
    const check = () => {
      if (stage === 0) {
        if (reply.length < 2) return
        if (reply[0] !== 0x05 || reply[1] !== 0x00) return fail(new Error("SOCKS5 refused the greeting."))
        stage = 1
        reply = reply.subarray(2)
        const hostBuf = Buffer.from(host)
        const request = Buffer.alloc(7 + hostBuf.length)
        request[0] = 0x05
        request[1] = 0x01
        request[2] = 0x00
        request[3] = 0x03
        request[4] = hostBuf.length
        hostBuf.copy(request, 5)
        request.writeUInt16BE(port, 5 + hostBuf.length)
        socket.write(request)
      }
      if (stage !== 1) return
      if (reply.length < 4) return
      if (reply[0] !== 0x05 || reply[1] !== 0x00) return fail(new Error("SOCKS5 refused the connection."))
      const atype = reply[3]
      const needed = atype === 0x01 ? 10 : atype === 0x04 ? 22 : atype === 0x03 ? 7 + reply[4]! : 0
      if (!needed) return fail(new Error("SOCKS5 answered an unknown address type."))
      if (reply.length < needed) return
      settled = true
      const extra = Buffer.from(reply.subarray(needed))
      cleanup()
      resolve({ socket, extra })
    }

    socket.setTimeout(HANDSHAKE_MS, () => fail(new Error("SOCKS5 handshake timed out.")))
    socket.once("error", fail)
    socket.once("close", closed)
    socket.once("connect", () => socket.write(Buffer.from([0x05, 0x01, 0x00])))
    socket.on("data", (chunk: Buffer) => {
      reply = Buffer.concat([reply, chunk])
      check()
    })
  })
}

export function startConnectProxy(listenPort: number, socksPort: number): Promise<ConnectProxy> {
  return new Promise((resolve, reject) => {
    const server = createServer((client) => {
      client.once("error", () => client.destroy())
      // Without this, a client that sends half a CONNECT line holds this connection until the app exits.
      client.setTimeout(HEADER_MS, () => client.destroy())
      let buffered = ""
      const onData = (chunk: Buffer) => {
        buffered += chunk.toString("latin1")
        const end = buffered.indexOf("\r\n\r\n")
        if (end === -1) {
          if (buffered.length > 8192) client.destroy()
          return
        }
        client.removeListener("data", onData)
        client.setTimeout(0)
        const line = buffered.slice(0, buffered.indexOf("\r\n"))
        const match = /^CONNECT\s+([^:\s]+):(\d+)\s+HTTP\/1\.[01]$/i.exec(line)
        if (!match) {
          client.end("HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n")
          return
        }
        const host = match[1]
        const port = Number(match[2])
        void socks5Connect(socksPort, host, port)
          .then(({ socket: upstream, extra }) => {
            client.write("HTTP/1.1 200 Connection Established\r\n\r\n")
            if (extra.length) client.write(extra)
            upstream.pipe(client)
            client.pipe(upstream)
            upstream.on("error", () => client.destroy())
            client.on("error", () => upstream.destroy())
            client.on("close", () => upstream.destroy())
            upstream.on("close", () => client.destroy())
          })
          .catch(() => client.end("HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n"))
      }
      client.on("data", onData)
    })
    server.once("error", reject)
    server.listen(listenPort, "127.0.0.1", () =>
      resolve({
        port: listenPort,
        close: () => new Promise<void>((done) => server.close(() => done())),
      }),
    )
  })
}
