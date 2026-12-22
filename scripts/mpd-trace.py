#!/usr/bin/env python3
"""Record what an MPD client and the mpd plugin really say to each other.

A client such as M.A.L.P. shows a wrong title or an "unsupported" and not the
exchange behind it. This stands between the two: point the client at this
port instead of the plugin's, do the gesture that goes wrong, and read the
dialogue, timed, both directions, one connection apart from another.

    # on the device, nothing to install; the client then uses port 6601
    python3 mpd-trace.py | tee mpd-trace.log
    # from a workstation, towards the device
    python3 mpd-trace.py --server 192.168.1.42:6600

Ctrl-C stops it. Pictures are counted, not printed. A device's trace holds
the titles it played: read it before sharing it.
"""

import argparse
import asyncio
import time

START = time.monotonic()


def say(who, arrow, text):
    print(f"{time.monotonic() - START:9.3f} #{who} {arrow} {text}", flush=True)


async def relay(reader, writer, who, arrow):
    """Copies line by line; a `binary: N` announces N raw bytes and a newline."""
    try:
        while line := await reader.readline():
            writer.write(line)
            text = line.decode("utf-8", "replace").rstrip("\r\n")
            say(who, arrow, text)
            if arrow == "<-" and text.startswith("binary: "):
                left = int(text.split()[1]) + 1
                while left and (chunk := await reader.read(min(left, 65536))):
                    writer.write(chunk)
                    left -= len(chunk)
            await writer.drain()
    except (ConnectionError, ValueError) as e:
        say(who, arrow, f"[{e!r}]")
    finally:
        say(who, arrow, "[closed]")
        writer.close()


async def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--server", default="127.0.0.1:6600", help="the plugin (default %(default)s)")
    parser.add_argument("--port", type=int, default=6601, help="where the client connects (default %(default)s)")
    args = parser.parse_args()
    host, _, port = args.server.rpartition(":")
    count = 0

    async def client(reader, writer):
        nonlocal count
        count += 1
        who = count
        say(who, "--", f"client {writer.get_extra_info('peername')[0]}")
        try:
            up_reader, up_writer = await asyncio.open_connection(host, int(port))
        except OSError as e:
            say(who, "--", f"[{args.server} unreachable: {e}]")
            writer.close()
            return
        await asyncio.gather(relay(reader, up_writer, who, "->"), relay(up_reader, writer, who, "<-"))

    server = await asyncio.start_server(client, None, args.port)
    say(0, "--", f"port {args.port} towards {args.server}")
    async with server:
        await server.serve_forever()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
