"""`make its-tcp` (docs/emulator.md, "TCP/IP").

Usage: tcp.py NEOKS10 DISK DIR

ITS boots with an IMP and the time server of the Chaosnet, and saves a checkpoint
(`--pace fast`). From the checkpoint,
with `--pace normal`, programs of this computer and ITS connect to each other. All
connections stay on the loopback interface. The TCP of ITS and that of the
host are the two ends, so each checks the NAT between them.
"""

import datetime
import ftplib
import io
import json
import re
import shutil
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

SOURCE = Path(__file__).resolve().parent
# The ports of the services of ITS that the NAT forwards.
SERVICES = {"ftp": 21, "telnet": 23, "smtp": 25, "finger": 79}
# In seconds, also for a computer with much other work.
TIMEOUT = 90


def fail(text):
    sys.exit(f"its-tcp: {text}")


class Its:
    """The running machine, with its console through the control socket."""

    def __init__(self, neoks10, where):
        self.neoks10 = neoks10
        self.where = where
        with open(where / "out.txt", "wb") as out:
            command = [neoks10, "run", "net.toml", "--checkpoint", "up.ckpt", "--pace", "normal"]
            self.process = subprocess.Popen(command, cwd=where, stdin=subprocess.DEVNULL, stdout=out)

    def wait(self):
        """Until the control socket answers."""
        command = [self.neoks10, "ctl", "cpu", "show"]
        end = time.monotonic() + TIMEOUT
        while subprocess.run(command, cwd=self.where, capture_output=True).returncode != 0:
            if self.process.poll() is not None or time.monotonic() > end:
                fail(f"the run from the checkpoint did not start: {self.where / 'out.txt'}")
            time.sleep(0.1)

    def control(self, *command):
        r = subprocess.run([self.neoks10, "ctl", *command], cwd=self.where, capture_output=True, text=True)
        if r.returncode != 0:
            fail(f"{command}: {r.stdout}{r.stderr}")
        return r.stdout

    def output(self):
        return (self.where / "out.txt").read_bytes().replace(b"\r", b"")

    def type(self, text, answer):
        """Type `text`, then wait for `answer` in the new output of the console."""
        start = len(self.output())
        self.control("cty", "send", text)
        end = time.monotonic() + TIMEOUT
        while answer.encode() not in self.output()[start:]:
            if time.monotonic() > end:
                fail(f"no {answer!r} after {text!r}: {self.output()[start:]!r}")
            time.sleep(0.05)


def read_until(s, text):
    s.settimeout(TIMEOUT)
    data = b""
    while text not in data:
        try:
            b = s.recv(4096)
        except TimeoutError:
            b = b""
        if not b:
            fail(f"the connection gave no {text!r}: {data!r}")
        data += b
    return data


def boot(neoks10, disk, where):
    ports = {}
    for name in SERVICES:
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            ports[name] = s.getsockname()[1]
    net = "[chaosnet]\n[imp]\n[imp.forward]\n" + "".join(f"{ports[k]} = {p}\n" for k, p in SERVICES.items())
    (where / "net.toml").write_text(net)
    (where / "its.toml").write_text((SOURCE / "its.toml").read_text() + net)
    shutil.copy(SOURCE / "tcp-boot.script", where)
    shutil.copyfile(disk, where / "rp0.dsk")
    command = [neoks10, "run", "its.toml", "--no-control", "--script", "tcp-boot.script"]
    with open(where / "boot.out", "wb") as out:
        if subprocess.run(command, cwd=where, stdin=subprocess.DEVNULL, stdout=out).returncode != 0:
            fail(f"ITS did not boot: {where / 'boot.out'}")
    # The date from the time server, in another time zone.
    date = re.search(r"IT IS NOW.*, ([A-Z]{3} +\d+, \d{4})", (where / "boot.out").read_text(errors="replace"))
    if not date:
        fail(f"ITS has no date: {where / 'boot.out'}")
    days = datetime.datetime.now() - datetime.datetime.strptime(" ".join(date[1].split()), "%b %d, %Y")
    if not -1 <= days.days <= 1:
        fail(f"ITS has the date {date[1]}")
    return ports


def to_its(ports):
    """Connections from this computer to the services of ITS."""
    with socket.create_connection(("127.0.0.1", ports["finger"])) as s:
        s.sendall(b"\r\n")
        read_until(s, b"NEOI")
    with socket.create_connection(("127.0.0.1", ports["smtp"])) as s:
        read_until(s, b"SMTP server")
        s.sendall(b"QUIT\r\n")
        read_until(s, b"221 ")
    with socket.create_connection(("127.0.0.1", ports["telnet"])) as s:
        # ITS waits for the answers to its Telnet options: DO 3, WILL 3, WILL 1, WILL 21.
        read_until(s, b"\xff\xfb\x15")
        s.sendall(b"\xff\xfb\x03\xff\xfd\x03\xff\xfd\x01\xff\xfe\x15")
        read_until(s, b"Happy hacking!")
        s.sendall(b":login neot\r")
        read_until(s, b"NON-EXISTENT DIRECTORY")
        s.sendall(b":listf sys;\r")
        read_until(s, b"FREE BLOCKS")


def files(ports):
    """Two files to ITS and back. ITS opens the data connections, to 127.0.0.1. It takes
    about 3 KB in each second: it acknowledges a full window only at its clock."""
    text = b"".join(b"line %d of a text\r\n" % k for k in range(250))
    image = bytes(k * k % 251 for k in range(45 * 128))
    with ftplib.FTP() as f:
        f.connect("127.0.0.1", ports["ftp"], timeout=TIMEOUT)
        f.set_pasv(False)
        f.sendcmd("USER anonymous")
        for name, kind, data in (("neoks1 text", "A", text), ("neoks1 image", "I", image)):
            f.voidcmd(f"TYPE {kind}")
            for command in ("STOR", "RETR"):
                with f.transfercmd(f"{command} .temp.;{name}") as s:
                    if command == "STOR":
                        s.sendall(data)
                    else:
                        back = b"".join(iter(lambda: s.recv(4096), b""))
                f.voidresp()
            f.delete(f".temp.;{name}")
            if back[: len(data)] != data or back[len(data) :].strip(b"\0\3\r\n\f"):
                fail(f"FTP, TYPE {kind}: {len(data)} bytes to ITS, {len(back)} other bytes back")


def from_its(its):
    """Connections of ITS: to the gateway, which is this computer, to another
    network, and to a port without a program."""
    listener = socket.create_server(("127.0.0.1", 0))
    port = listener.getsockname()[1]

    def serve():
        for _ in range(2):
            s = listener.accept()[0]
            s.sendall(b"hello from the host\r\n")
            read_until(s, b"\n")
            s.sendall(b"goodbye\r\n")
            s.close()

    threading.Thread(target=serve, daemon=True).start()
    for host in ("192.168.1.2", "127.0.0.1"):
        its.type(f":telnet {port:o},{host}\\r", "hello from the host")
        its.type("hello\\r", ":KILL")
    listener.close()
    its.type(f":telnet {port:o},192.168.1.2\\r", "refused by foreign host")


def main():
    neoks10, disk, where = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    shutil.rmtree(where, ignore_errors=True)
    where.mkdir(parents=True)
    ports = boot(neoks10, disk, where)
    its = Its(neoks10, where)
    try:
        its.wait()
        its.type("\\x1a", "Happy hacking!")
        its.type(":login neoi\\r", "NON-EXISTENT DIRECTORY")
        to_its(ports)
        files(ports)
        from_its(its)
        show = json.loads(its.control("--json", "imp", "show"))["result"]
        its.control("quit")
        its.process.wait(TIMEOUT)
    finally:
        its.process.kill()
    for name in ("rp0.dsk", "up.ckpt", "up.ckpt.disk0"):
        (where / name).unlink()
    print(
        "its-tcp: FINGER, SMTP, TELNET and FTP to ITS, and TELNET from ITS;",
        f"{show['from_its']} datagrams from ITS, {show['to_its']} to ITS",
    )


if __name__ == "__main__":
    main()
