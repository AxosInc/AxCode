import { connect, createServer, type Socket } from "node:net"

export type ConnectProxy = { port: number; close: () => Promise<void> }

/**
 * SOCKS5 through a slot's listener. The HTTP side reuses the same WARP session instead of opening a
 * second one that could land on another PoP and report a different exit.
 */
function socks5Connect(socksPort: number, host: string, port: number): Promise<{ socket: Socket; extra: Buffer }> {
  return new Promise((resolve, reject) => {
    const socket = connect({ host: "127.0.0.1", port: socksPort })
    let stage = 0
    const fail = (error: Error) => {
      socket.destroy()
      reject(error)
    }
    socket.setTimeout(20_000, () => fail(new Error("SOCKS5 handshake timed out.")))
    socket.once("error", fail)
    socket.once("connect", () => socket.write(Buffer.from([0x05, 0x01, 0x00])))
    socket.on("data", function onData(chunk: Buffer) {
      if (stage !== 0) return
      if (chunk.length < 2 || chunk[0] !== 0x05 || chunk[1] !== 0x00) return fail(new Error("SOCKS5 refused the greeting."))
      stage = 1
      socket.removeListener("data", onData)
      socket.removeListener("error", fail)
      socket.removeAllListeners("timeout")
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
      socket.once("data", (reply) => {
        if (reply.length < 2 || reply[0] !== 0x05 || reply[1] !== 0x00) {
          return fail(new Error("SOCKS5 refused the connection."))
        }
        const headerLength = reply[3] === 0x01 ? 10 : reply[3] === 0x04 ? 22 : 7 + (reply[4] ?? 0)
        const extra = reply.subarray(Math.min(headerLength, reply.length))
        socket.setTimeout(0)
        resolve({ socket, extra: Buffer.from(extra) })
      })
    })
  })
}

export function startConnectProxy(listenPort: number, socksPort: number): Promise<ConnectProxy> {
  return new Promise((resolve, reject) => {
    const server = createServer((client) => {
      client.once("error", () => client.destroy())
      let buffered = ""
      const onData = (chunk: Buffer) => {
        buffered += chunk.toString("latin1")
        const end = buffered.indexOf("\r\n\r\n")
        if (end === -1) {
          if (buffered.length > 8192) client.destroy()
          return
        }
        client.removeListener("data", onData)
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
