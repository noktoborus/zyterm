-- A file onto a device that has nothing but `cat`.
-- In canonical mode Ctrl+D delivers a partial line. On an empty line
-- it ends the input. Ctrl+C can discard bytes the device has yet to read.
local function send(path)
    local name = path:match("([^/\\]+)$") or path
    local size = assert(zyt.fs.stat(path)).size
    local last = zyt.codec.slice(path, size, 1)
    zyt.line.type(string.format("cat > %s", zyt.shell.quote_posix(name)))
    zyt.time.sleep(700)

    local program = zyt.proc.spawn{ command = "cat", args = { path } }
    local carrying = program:attach_to_line{ stderr = "notice" }
    local code = carrying:wait(600000)
    if last ~= "" and last ~= "\n" and last ~= "\r" then
        zyt.line.write_key("ctrl+d")
    end
    zyt.line.write_key("ctrl+d")
    zyt.line.wait_drained()

    if code and code ~= 0 then
        error(string.format("cat ended with %d", code), 0)
    end
    zyt.notice.info(string.format(
        "%s went into the line; nothing on the device says whether it is whole",
        name
    ))
end

return {

    send = function()
        local picked = zyt.ui.pick{ kind = "file", title = "Cat file: what goes onto the device" }
        if picked then
            send(picked[1])
        end
    end,

    -- One file at a time: `cat` on the far end writes one.
    drop = function()
        local paths = zyt.target.paths()
        if #paths ~= 1 then
            error("cat carries one file at a time", 0)
        end
        send(paths[1])
    end,

    -- A run stopped midway leaves `cat` reading on the device; the key goes
    -- behind whatever is still queued, since nothing may be waited for here.
    cleanup = function()
        zyt.line.write_key("ctrl+c")
    end,
}
