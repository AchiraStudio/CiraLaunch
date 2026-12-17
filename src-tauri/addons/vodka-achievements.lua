-- Achievements for games started through Vodka, read from SumoNoir's "Achievements" mod.
-- The mod keeps unlocks in <data folder>/achievements/progress.txt and has the names built
-- and icons built into Achievements.dll. This script reads those and saves a copy of the icons
-- into CiraLaunch's add-on cache. It changes nothing belonging to Vodka or the game.

local M = {
    name = "Vodka Achievements",
    version = "1.1",
    description = "Shows unlocks and progress from the Achievements mod for Vodka.",
    -- The mod already shows a pop-up in game. Set to true to get CiraLaunch's pop-up as well.
    notify = false,
}

local function folder_of(path)
    return path:match("^(.*)[\\/][^\\/]*$") or "."
end

local function set(value)
    if value and value ~= "" then return value end
end

-- Where Vodka keeps launcher-config.json: beside the launcher in portable mode, else in %APPDATA%.
local function vodka_home(game)
    local beside = folder_of(game.exe)
    if host.exists(beside .. "\\vodka-portable.txt") then
        for _, home in ipairs({ beside .. "\\app.skuza.vodka", beside }) do
            if host.exists(home .. "\\launcher-config.json") then return home end
        end
    end
    return (host.env("APPDATA") or "") .. "\\app.skuza.vodka"
end

-- Read on every call, so a folder changed in Vodka's settings is picked up straight away.
local function vodka_paths(game)
    local text = host.read(vodka_home(game) .. "\\launcher-config.json")
    if not text then return {} end
    return host.json(text).paths or {}
end

local function mods_dir(game)
    return set(vodka_paths(game).modsDir) or folder_of(game.exe) .. "\\mods"
end

-- Your data folder from Vodka's settings, then LARP_DATA_DIR, then Vodka's default.
local function achievements_dir(game)
    local data = set(vodka_paths(game).dataDir) or set(host.env("LARP_DATA_DIR")) or vodka_home(game) .. "\\data"
    data = data:gsub("[\\/]+$", "")
    -- Also accept a setting that already points at the achievements folder.
    if host.exists(data .. "\\progress.txt") then return data end
    return data .. "\\achievements"
end

function M.matches(game)
    local exe = game.exe:lower()
    if not (exe:match("vodka%-launcher%.exe$") or exe:match("vodka%.exe$")) then
        return false
    end
    return host.exists(mods_dir(game) .. "\\Achievements.dll")
end

-- Reads "id <tab> name <tab> description" rows starting at position `at`.
local function rows_from(text, at)
    local rows = {}
    while true do
        local id, name, description, after = text:match("^(%d+)\t([^\t\r\n%z]+)\t([^\r\n%z]*)()", at)
        if not id then return rows end
        rows[#rows + 1] = { id = id, name = name, description = description }
        at = text:match("^\r?\n()", after) or after
    end
end

-- The DLL holds one table per language; the English one is recognised by its wording.
local function english_score(rows)
    local score = 0
    for _, row in ipairs(rows) do
        if row.description:match("^Complete ") or row.description:match("^Hidden%.") or row.description:find(" the ", 1, true) then
            score = score + 1
        end
    end
    return score
end

local function achievement_names(mods, dll)

    -- A name pack installed next to the mod wins over the built-in names.
    local pack = host.read(mods .. "\\achievements\\names.en.tsv")
    if pack then
        local start = pack:find("\n%d+\t")
        local rows = rows_from(pack, pack:match("^%d+\t") and 1 or (start and start + 1) or 1)
        if #rows > 0 then return rows end
    end

    if not dll then return {} end
    local best, best_score, from = {}, -1, 1
    while true do
        local _, header_end = dll:find("# id\tname\tdescription", from, true)
        if not header_end then return best end
        local first_row = dll:match("^\r?\n()", header_end + 1)
        if first_row then
            local rows = rows_from(dll, first_row)
            local score = english_score(rows)
            if score > best_score then best, best_score = rows, score end
        end
        from = header_end + 1
    end
end

local PNG = "\137PNG\r\n\26\n"

-- The position just past the PNG starting at `start`, found by walking its chunks.
local function png_end(data, start)
    local at = start + #PNG
    while at + 11 <= #data do
        local length = string.unpack(">I4", data, at)
        local kind = data:sub(at + 4, at + 7)
        at = at + 12 + length
        if kind == "IEND" then return at end
    end
end

-- The mod's icons are PNGs stored in achievement order. They are only used when there is exactly
-- one per achievement, so a changed layout shows no icon rather than the wrong one.
local function built_in_icons(dll, count)
    local found, from = {}, 1
    while dll do
        local start = dll:find(PNG, from, true)
        if not start then break end
        local finish = png_end(dll, start)
        if finish then found[#found + 1] = { start, finish - 1 } end
        from = finish or start + 1
    end
    if #found ~= count then return {} end
    return found
end

-- Lines look like "13 11 0": id, percent done, unlock time (0 while locked).
local function read_progress(path)
    local progress = {}
    for id, percent, time in ("\n" .. (host.read(path) or "")):gmatch("\n(%d+)[ \t]+([%d%.]+)[ \t]+(%d+)") do
        progress[id] = { percent = tonumber(percent) or 0, time = tonumber(time) or 0 }
    end
    return progress
end

local function icon_for(id, folders)
    for _, folder in ipairs(folders) do
        for _, extension in ipairs({ "png", "jpg", "jpeg", "webp" }) do
            local path = folder .. "\\" .. id .. "." .. extension
            if host.exists(path) then return path end
        end
    end
end

-- Mirrors the mod's own "hidden = hide" setting for secret achievement names.
local function hides_secrets(data)
    local config = host.read(data .. "\\config.ini") or ""
    return ("\n" .. config):match("\n%s*hidden%s*=%s*show") == nil
end

function M.achievements(game)
    local data = achievements_dir(game)
    local progress_file = data .. "\\progress.txt"
    local progress = read_progress(progress_file)
    local mods = mods_dir(game)
    local icon_folders = { data .. "\\icons", mods .. "\\achievements\\icons" }
    local secret = hides_secrets(data)

    local dll = host.read(mods .. "\\Achievements.dll")
    local rows = achievement_names(mods, dll)
    local built_in = built_in_icons(dll, #rows)

    local list = {}
    for _, row in ipairs(rows) do
        local state = progress[row.id] or { percent = 0, time = 0 }
        local unlocked = state.time > 0 or state.percent >= 100
        local concealed = secret and not unlocked and row.description:match("^Hidden%.") ~= nil

        -- Every built-in icon is saved, so the cache folder holds the full set.
        local span = built_in[tonumber(row.id)]
        local extracted = span and host.save_image(row.id, dll:sub(span[1], span[2]))
        -- Your own icon files win over the built-in ones. A concealed achievement shows neither.
        local icon
        if not concealed then
            icon = icon_for(row.id, icon_folders) or extracted
        end
        list[#list + 1] = {
            id = row.id,
            name = concealed and "Hidden achievement" or row.name,
            description = row.description,
            unlocked = unlocked,
            unlocked_at = state.time > 0 and state.time or nil,
            progress = (not unlocked and state.percent > 0) and state.percent or nil,
            icon = icon,
        }
    end

    return { list = list, watch = { progress_file } }
end

return M
