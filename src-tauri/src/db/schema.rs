use rusqlite::Connection;

pub fn run_migrations(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY
        )",
        [],
    )?;

    let current_version: i32 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    if current_version < 1 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE games (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                exe_path TEXT NOT NULL,
                playtime_seconds INTEGER DEFAULT 0,
                last_played TEXT,
                cover_path TEXT,
                background_path TEXT,
                description TEXT,
                developer TEXT,
                genre TEXT,
                rating REAL,
                igdb_id INTEGER,
                steam_app_id INTEGER,
                custom_cover INTEGER DEFAULT 0,
                launch_args TEXT,
                install_dir TEXT
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
        tx.commit()?;
    }

    if current_version < 2 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE achievements (
                game_id TEXT NOT NULL,
                api_name TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT,
                unlocked INTEGER DEFAULT 0,
                unlock_time TEXT,
                PRIMARY KEY (game_id, api_name)
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (2)", [])?;
        tx.commit()?;
    }

    if current_version < 3 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE scan_paths (
                id TEXT PRIMARY KEY,
                path TEXT NOT NULL,
                enabled INTEGER DEFAULT 1
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (3)", [])?;
        tx.commit()?;
    }

    if current_version < 4 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "ALTER TABLE games ADD COLUMN source TEXT DEFAULT 'manual'",
            [],
        )?;
        tx.execute("ALTER TABLE games ADD COLUMN added_at TEXT", [])?;
        tx.execute("ALTER TABLE games ADD COLUMN installed_size INTEGER", [])?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (4)", [])?;
        tx.commit()?;
    }

    if current_version < 5 {
        crate::settings::init_table(conn)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (5)", [])?;
        tx.commit()?;
    }

    if current_version < 6 {
        crate::settings::init_table(conn)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (6)", [])?;
        tx.commit()?;
    }

    if current_version < 7 {
        crate::settings::init_table(conn)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (7)", [])?;
        tx.commit()?;
    }

    if current_version < 8 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS metadata_cache (
                game_title TEXT PRIMARY KEY,
                rawg_id INTEGER NOT NULL,
                cover_url TEXT NOT NULL,
                description TEXT,
                developer TEXT,
                publisher TEXT,
                release_date TEXT,
                genres TEXT,
                tags TEXT,
                metacritic_score INTEGER,
                background_image TEXT,
                platforms TEXT,
                rating REAL,
                cached_at INTEGER NOT NULL
            )",
            [],
        )?;
        tx.execute(
            "CREATE INDEX IF NOT EXISTS idx_game_title ON metadata_cache(game_title)",
            [],
        )?;
        tx.execute(
            "CREATE INDEX IF NOT EXISTS idx_rawg_id ON metadata_cache(rawg_id)",
            [],
        )?;

        let _ = tx.execute("ALTER TABLE games ADD COLUMN publisher TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN release_date TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN genres TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN tags TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN metacritic_score INTEGER", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN platforms TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN repack_info TEXT", []);

        tx.execute("INSERT INTO schema_migrations (version) VALUES (8)", [])?;
        tx.commit()?;
    }

    if current_version < 9 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN run_as_admin INTEGER DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (9)", [])?;
        tx.commit()?;
    }

    if current_version < 10 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS folder_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                data TEXT NOT NULL
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (10)", [])?;
        tx.commit()?;
    }

    if current_version < 11 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY,
                username TEXT NOT NULL,
                steam_id TEXT,
                avatar_url TEXT,
                is_default INTEGER DEFAULT 0,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (11)", [])?;
        tx.commit()?;
    }

    if current_version < 12 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS os_integration (
                game_id TEXT PRIMARY KEY REFERENCES games(id) ON DELETE CASCADE,
                has_desktop_shortcut INTEGER DEFAULT 0,
                has_start_menu_shortcut INTEGER DEFAULT 0,
                has_registry_entry INTEGER DEFAULT 0
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (12)", [])?;
        tx.commit()?;
    }

    if current_version < 13 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS extensions (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                version TEXT NOT NULL,
                kind TEXT NOT NULL,
                checksum TEXT NOT NULL,
                enabled INTEGER DEFAULT 0,
                consent_given INTEGER DEFAULT 0,
                permissions TEXT
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (13)", [])?;
        tx.commit()?;
    }

    if current_version < 14 {
        crate::settings::init_table(conn)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (14)", [])?;
        tx.commit()?;
    }

    if current_version < 15 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN session_count INTEGER DEFAULT 0",
            [],
        );
        let _ = tx.execute("ALTER TABLE games ADD COLUMN first_played TEXT", []);
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN achievements_unlocked INTEGER DEFAULT 0",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN achievements_total INTEGER DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (15)", [])?;
        tx.commit()?;
    }

    if current_version < 16 {
        crate::settings::init_table(conn)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (16)", [])?;
        tx.commit()?;
    }

    if current_version < 17 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN manual_achievement_path TEXT",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (17)", [])?;
        tx.commit()?;
    }

    if current_version < 18 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS playtime_orphans (
                steam_app_id TEXT,
                title_key    TEXT,
                playtime_seconds INTEGER NOT NULL DEFAULT 0,
                session_count    INTEGER NOT NULL DEFAULT 0,
                first_played     TEXT,
                last_played      TEXT,
                achievements_unlocked INTEGER NOT NULL DEFAULT 0,
                achievements_total INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (steam_app_id, title_key)
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (18)", [])?;
        tx.commit()?;
    }

    if current_version < 19 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE playtime_orphans ADD COLUMN achievements_unlocked INTEGER NOT NULL DEFAULT 0", []);
        let _ = tx.execute(
            "ALTER TABLE playtime_orphans ADD COLUMN achievements_total INTEGER NOT NULL DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (19)", [])?;
        tx.commit()?;
    }

    if current_version < 20 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE games ADD COLUMN crack_type TEXT", []);
        let _ = tx.execute("ALTER TABLE games ADD COLUMN app_id     TEXT", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (20)", [])?;
        tx.commit()?;
    }

    if current_version < 21 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN detected_metadata_path TEXT",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN detected_earned_state_path TEXT",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (21)", [])?;
        tx.commit()?;
    }

    if current_version < 22 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE profiles ADD COLUMN xp INTEGER NOT NULL DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (22)", [])?;
        tx.commit()?;
    }

    if current_version < 23 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE games ADD COLUMN logo_path TEXT", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (23)", [])?;
        tx.commit()?;
    }

    if current_version < 24 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE profiles ADD COLUMN supabase_user_id TEXT", []);
        let _ = tx.execute(
            "ALTER TABLE profiles ADD COLUMN is_cloud_synced INTEGER NOT NULL DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (24)", [])?;
        tx.commit()?;
    }

    if current_version < 25 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE profiles ADD COLUMN private_key TEXT", []);
        let _ = tx.execute("ALTER TABLE profiles ADD COLUMN public_key TEXT", []);

        let _ = tx.execute(
            "CREATE TABLE IF NOT EXISTS local_messages (
                id TEXT PRIMARY KEY,
                contact_id TEXT NOT NULL,
                is_mine INTEGER NOT NULL,
                plain_text TEXT NOT NULL,
                timestamp INTEGER NOT NULL
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (25)", [])?;
        tx.commit()?;
    }

    if current_version < 27 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE games ADD COLUMN manual_save_path TEXT", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (27)", [])?;
        tx.commit()?;
    }

    if current_version < 28 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN custom_ach_sound_path TEXT",
            [],
        );
        let _ = tx.execute("ALTER TABLE games ADD COLUMN custom_bgm_path TEXT", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (28)", [])?;
        tx.commit()?;
    }

    if current_version < 29 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN launcher_bgm_path TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN default_ach_sound_path TEXT NOT NULL DEFAULT ''",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (29)", [])?;
        tx.commit()?;
    }

    if current_version < 30 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN execution_method TEXT NOT NULL DEFAULT 'direct'",
            [],
        );
        let _ = tx.execute("ALTER TABLE games ADD COLUMN launcher_path TEXT", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (30)", [])?;
        tx.commit()?;
    }

    if current_version < 31 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN launcher_bgm_paths TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN bgm_play_unfocused BOOLEAN NOT NULL DEFAULT 0",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN bgm_play_in_tray BOOLEAN NOT NULL DEFAULT 0",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN bgm_shuffle BOOLEAN NOT NULL DEFAULT 0",
            [],
        );
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN default_launcher_path TEXT NOT NULL DEFAULT ''",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (31)", [])?;
        tx.commit()?;
    }

    if current_version < 32 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN custom_bgm_paths TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (32)", [])?;
        tx.commit()?;
    }

    if current_version < 33 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE settings ADD COLUMN auto_close_launcher BOOLEAN NOT NULL DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (33)", [])?;
        tx.commit()?;
    }

    if current_version < 34 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute(
            "ALTER TABLE games ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0",
            [],
        );
        tx.execute("INSERT INTO schema_migrations (version) VALUES (34)", [])?;
        tx.commit()?;
    }

    if current_version < 35 {
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "CREATE TABLE IF NOT EXISTS http_downloads (
                id               TEXT PRIMARY KEY,
                url              TEXT NOT NULL,
                save_path        TEXT NOT NULL,
                filename         TEXT NOT NULL,
                folder_name      TEXT,
                status           TEXT NOT NULL DEFAULT 'pending',
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                total_bytes      INTEGER NOT NULL DEFAULT 0,
                error_message    TEXT
            )",
            [],
        )?;
        tx.execute("INSERT INTO schema_migrations (version) VALUES (35)", [])?;
        tx.commit()?;
    }

    // ── MIGRATION 36: Backfill install_dir from exe_path for all existing games. ──
    // The launcher was previously using install_dir as the working directory, but
    // it was never updated when a user edited the exe path. This migration ensures
    // every game has install_dir set to the folder containing its exe, which also
    // matches the "Start in" behavior of Windows shortcuts for custom launch args.
    if current_version < 36 {
        let tx = conn.unchecked_transaction()?;

        // Collect into an owned Vec immediately so `stmt` is dropped before we prepare the next one.
        let game_paths: Vec<(String, String)> = {
            let mut stmt = tx.prepare(
                "SELECT id, exe_path FROM games WHERE install_dir IS NULL OR trim(install_dir) = ''"
            )?;
            let rows: Vec<(String, String)> = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?
                .filter_map(|r| r.ok())
                .collect();
            rows
            // `stmt` is dropped here, releasing the borrow on `tx`
        };

        // Now prepare the update — `stmt` above is already gone.
        {
            let mut update_stmt = tx.prepare(
                "UPDATE games SET install_dir = ?1 WHERE id = ?2"
            )?;

            for (id, exe_path) in &game_paths {
                let clean_exe = exe_path.trim().trim_matches('"').trim().to_string();
                let parent_dir = std::path::Path::new(&clean_exe)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty());

                if let Some(dir) = parent_dir {
                    let _ = update_stmt.execute(rusqlite::params![dir, id]);
                }
            }
            // `update_stmt` is dropped here, releasing its borrow on `tx`
        }

        tx.execute("INSERT INTO schema_migrations (version) VALUES (36)", [])?;
        tx.commit()?;

        log::info!("Migration 36: Backfilled install_dir from exe_path for all existing games.");
    }

    // Restores a column whose ALTER was dropped in v0.1.3: databases created since then lack it,
    // so every game insert failed. The result is ignored because older databases already have it.
    if current_version < 37 {
        let tx = conn.unchecked_transaction()?;
        let _ = tx.execute("ALTER TABLE games ADD COLUMN is_favorite INTEGER DEFAULT 0", []);
        tx.execute("INSERT INTO schema_migrations (version) VALUES (37)", [])?;
        tx.commit()?;
    }

    Ok(())
}
