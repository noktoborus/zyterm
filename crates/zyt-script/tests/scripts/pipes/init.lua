-- A script talking to a program through its pipes.
return {
    send = function()
        local status, out, err = zyt.proc.run{ line = "printf hello; printf world >&2", timeout = 1000 }
        assert(status == 0 and out == "hello" and err == "world")
        local data = string.rep("a", 512 * 1024)
        status, out = zyt.proc.run{ command = "cat", input = data, timeout = 5000 }
        assert(status == 0 and out == data)
        status = zyt.proc.run{ command = "sleep", args = { "10" }, input = data, timeout = 100 }
        assert(status == nil)
        local chunks = zyt.proc.spawn{ line = "printf 'abcdefgh\nijk'" }
        assert(chunks:wait(1000) == 0)
        assert(chunks:read(3) == "abc" and chunks:read(2) == "de")
        assert(chunks:read_line() == "fgh" and chunks:read(5) == "ijk")
        assert(chunks:read() == nil)
        local program = zyt.proc.spawn{ command = "sh", args = { "-c", "read one; echo \"got $one\"; echo bad 1>&2" } }
        program:write("hello\n")
        program:close_stdin()
        local said = program:read_line(5000)
        local complaint = program:read_err_line(5000)
        local code = program:wait(5000)
        zyt.term.print(said .. " code " .. tostring(code) .. " said " .. complaint)
    end,
}
