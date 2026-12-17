# Add-on scripts

A script supplies achievements for games CiraLaunch can't read on its own. Put `.lua` files in
the add-ons folder (Settings > Add-ons > Open folder). `vodka-achievements.lua` here is a full example.

```lua
return {
    name = "My game",
    version = "1.0",
    description = "What it reads.",
    notify = true, -- CiraLaunch pop-up on new unlocks

    matches = function(game)
        -- game.id, title, exe, args, install_dir, steam_app_id
        return game.title == "My game"
    end,

    achievements = function(game)
        local save = game.install_dir .. "\\save.txt"
        local text = host.read(save) or ""
        return {
            list = {
                -- Also optional: description, hidden, unlocked_at (unix seconds),
                -- progress (0-100), icon (image path), rarity (percent of players).
                { id = "1", name = "First win", unlocked = text:find("win", 1, true) ~= nil },
            },
            watch = { save }, -- re-read when these files change while the game runs
        }
    end,
}
```

`host` offers `read(path)`, `exists(path)`, `list(folder)`, `env(name)`, `json(text)`, `log(text)`
and `save_image(name, bytes)`, which saves a PNG, JPEG or WebP into the script's own folder under
`addons/cache` and returns its path.
Lua's `string`, `table`, `math` and `utf8` libraries are available. Apart from `save_image`, scripts cannot write
files; they cannot start programs or use the network, and are stopped after 3 seconds.
