"""GDB pretty-printers for Jolt runtime types (JoltString, JoltArray)."""

import gdb


class JoltStringPrinter:
    def __init__(self, val):
        self.val = val

    def to_string(self):
        try:
            addr = int(self.val.address)
            inf = gdb.selected_inferior()
            raw = bytes(inf.read_memory(addr, 24))
            last = raw[23]
            if (last & 0x80) != 0:
                length = last & 0x7F
                if length > 23:
                    return f"<corrupt SSO len={length}>"
                return raw[:length].decode("utf-8", errors="replace")
            ptr_size = gdb.lookup_type("void").pointer().sizeof
            start = int.from_bytes(raw[0:ptr_size], "little")
            length = int.from_bytes(raw[ptr_size : ptr_size * 2], "little")
            if length == 0 or start == 0:
                return ""
            read_len = min(length, 4096)
            mem = bytes(inf.read_memory(start, read_len))
            suffix = "..." if length > read_len else ""
            return mem.decode("utf-8", errors="replace") + suffix
        except Exception as exc:
            return f"<JoltString error: {exc}>"

    def display_hint(self):
        return "string"


class JoltArrayPrinter:
    def __init__(self, val):
        self.val = val

    def to_string(self):
        try:
            addr = int(self.val)
            if addr == 0:
                return "Array(null)"
            inf = gdb.selected_inferior()
            ptr_size = gdb.lookup_type("void").pointer().sizeof
            hdr = bytes(inf.read_memory(addr, ptr_size * 4))
            length = int.from_bytes(hdr[ptr_size : ptr_size * 2], "little")
            cap = int.from_bytes(hdr[ptr_size * 2 : ptr_size * 3], "little")
            elem = int.from_bytes(hdr[ptr_size * 3 : ptr_size * 4], "little")
            return f"Array(len={length}, cap={cap}, elem={elem}B)"
        except Exception as exc:
            return f"<JoltArray error: {exc}>"


def jolt_lookup(val):
    name = val.type.strip_typedefs().name or ""
    if name == "JoltString":
        return JoltStringPrinter(val)
    if name == "JoltArray":
        return JoltArrayPrinter(val)
    return None


gdb.pretty_printers.append(jolt_lookup)
