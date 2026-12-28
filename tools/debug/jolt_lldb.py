"""LLDB pretty-printers for Jolt runtime types (JoltString, JoltArray)."""

import lldb

SSO_FLAG = 0x8000000000000000


def jolt_string_summary(valobj, _internal_dict):
    try:
        raw = valobj.GetData()
        if raw.GetByteSize() < 24:
            return "<invalid JoltString>"
        err = lldb.SBError()
        raw_bytes = bytes(raw.ReadRawData(err, 0, 24))
        if err.Fail() or len(raw_bytes) < 24:
            return "<unreadable JoltString>"
        last = raw_bytes[23]
        if (last & 0x80) != 0:
            length = last & 0x7F
            if length > 23:
                return f"<corrupt SSO len={length}>"
            text = raw_bytes[:length].decode("utf-8", errors="replace")
            return repr(text)
        ptr_size = valobj.GetTarget().GetAddressByteSize()
        start = int.from_bytes(raw_bytes[0:ptr_size], "little")
        length = int.from_bytes(raw_bytes[ptr_size : ptr_size * 2], "little")
        if length == 0 or start == 0:
            return '""'
        read_len = min(length, 4096)
        proc = valobj.GetProcess()
        mem = proc.ReadMemory(start, read_len, err)
        if err.Fail():
            return f"<string len={length} @0x{start:x}>"
        text = mem.decode("utf-8", errors="replace")
        suffix = "..." if length > read_len else ""
        return repr(text) + suffix
    except Exception as exc:
        return f"<JoltString error: {exc}>"


def jolt_array_summary(valobj, _internal_dict):
    try:
        addr = valobj.GetValueAsUnsigned(0)
        if addr == 0:
            return "Array(null)"
        proc = valobj.GetProcess()
        ptr_size = valobj.GetTarget().GetAddressByteSize()
        err = lldb.SBError()
        hdr = proc.ReadMemory(addr, ptr_size * 4, err)
        if err.Fail() or len(hdr) < ptr_size * 4:
            return f"Array(@0x{addr:x})"
        length = int.from_bytes(hdr[ptr_size : ptr_size * 2], "little")
        cap = int.from_bytes(hdr[ptr_size * 2 : ptr_size * 3], "little")
        elem = int.from_bytes(hdr[ptr_size * 3 : ptr_size * 4], "little")
        return f"Array(len={length}, cap={cap}, elem={elem}B)"
    except Exception as exc:
        return f"<JoltArray error: {exc}>"


def __lldb_init_module(debugger, _internal_dict):
    debugger.HandleCommand(
        "type summary add -F jolt_lldb.jolt_string_summary -x '^JoltString$' -w jolt"
    )
    debugger.HandleCommand(
        "type summary add -F jolt_lldb.jolt_array_summary -x '^JoltArray$' -w jolt"
    )
    debugger.HandleCommand("type category enable jolt")
