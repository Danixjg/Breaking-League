# Demo script

About 10 minutes, on the Windows machine. Spec: `specs/06-app.md` § Demo script (App with Foundation and Video).

## Before the demo (once)

1. **Data.** Clone Cloud9's data next to the repo, League files only (see `AGENTS.md`):
   ```powershell
   git clone --filter=blob:none --sparse https://github.com/cloud9esports/stl-hackathon-2026-grid-starter.git
   git -C stl-hackathon-2026-grid-starter sparse-checkout set lol meta
   ```
2. **Models.** Train them from the repo root. They are written to `.cache/models/` and their metrics to `.cache/metrics/`. Never commit either.
   ```powershell
   cargo run --release -p draft-engine --bin train
   cargo run --release -p itemization --bin train
   cargo run --release -p predict --bin train
   ```
3. **Icons and minimap.** Download them with `cargo run -p champions --features refresh --bin refresh`. You can skip this, because the app downloads missing sprite sheets in the background and shows initials until they arrive.
4. **The app.** Use one of these:
   - `cargo tauri dev` from the repo root;
   - the installer `target/release/bundle/nsis/Breaking League_0.1.0_x64-setup.exe`;
   - the portable `target/release/breaking-league.exe`.

   All three come from `scripts/check.ps1 -Installer` or `cargo tauri build`.
   - From the repo, the app reads `.cache/` and the sibling data clone.
   - Installed or portable, set both paths in **Settings**.
5. **Rehearse.** Run the command below. It walks steps 1, 3, 4, 5 and 7 on the real data and prints what each step will show.
   ```powershell
   cargo test --release -p app --test demo_rehearsal -- --ignored --nocapture
   ```
6. **Check the app.**
   - **Settings → Models:** all three are *Loaded*, each with its metrics lines.
   - **Banner:** no "Models not loaded" banner shows.
   - **Scout:** says the games are ready. The first-objective timings fill in after about 30 s.

## 1. Draft — Sandbox (1.5 min)

1. Go to **Draft**, switch to **Sandbox**, then choose **Ranked Solo** with blue side.
2. Click the top suggestion on every turn.
   - Point at the evidence line under each suggestion, such as "Picked or banned in 68% of games, n = 412".
   - Ranked Solo bans are simultaneous; the app records them in the client's order.
3. Point at **Pick order** (it is there from the first turn, and it updates on every click).
   - Each row reads "Slot N locks <champion>".
   - When a contested champion is better locked early for a later player, the panel says "Slot 1 locks <champion> for Slot 4, then trade", and lists the trade.
   - With the default roles, the trained model already plans trades; the rehearsal prints them.
   - If none shows, open **Players** and give a late slot a small pool containing a contested champion.
4. **Undo** and **Reset** work, and **Tournament** switches to the 20-step pro draft.

## 2. Draft — Live (1.5 min)

1. Start the League client, then enter a champ select (a custom game with bots, or a normal queue).
2. The Draft screen switches to **Live**. The banner says the client is connected.
3. As bans and picks lock, the columns, the current turn and the suggestions update right away (the client pushes over its WebSocket). A ban turn used without a ban shows as **No ban**.
4. **"Your build so far"** under the draft updates as enemy picks lock.
5. Say this out loud: the app only reads. It never hovers, locks or bans (`lcu-client` sends GET requests and one WAMP subscribe, and tests enforce this).

## 3. Builds — K'Sante into LYON (1.5 min)

1. Go to **Library**, search "K'Sante", and click the champion. **Builds** opens.
2. Enter LYON's champions from the rehearsal's step 3, which prints them, as the enemy team. Set the lane opponent.
3. Walk through the screen:
   - the damage-profile bar;
   - the recommended path (boots, then core items, each with its rate and "vs this comp" lift);
   - situational items and when to buy them;
   - the comparison table, showing how the build changes against other comp types.
4. Open **Pro example**. It names the pro, the match and the real item timings. Compare them with Thanatos's own build in the LYON game; the rehearsal prints his final items.

## 4. Scout — Cloud9 Kia (1 min)

1. Go to **Scout** and choose **Cloud9 Kia**.
2. Show the record, then the most-picked and most-banned champions, and the champions banned against them.
3. Show the first-objective timings: first dragon, herald, tower and baron.
4. Filter by event and by date range.

## 5. Review — one Cloud9 Kia game (2 min)

1. Go to **Review**, search "LYON", and open the game the rehearsal names.
2. The timeline bar shows moments coloured by tag. Click the three moments the rehearsal lists (highest severity first).
3. For each moment:
   - the side panel shows the tags with their detail text;
   - the minimap shows every champion at that moment, with events marked;
   - pick the focus player to see the **predicted** arrow (dashed: where pros went) and the **actual** arrow (solid);
   - the odds show what pros did in the same spot.
4. Scrub ±60 s around a moment.

## 6. Lesson — same game with its VOD (1.5 min, Video agent)

1. In **Review**, click **Attach recording** and choose the game's video file. It is local only and never committed.
2. Calibrate:
   - pick a sync anchor (game start, or the first blood the app proposes);
   - set the minimap rectangle.
3. The video and the synced minimap now play side by side.
4. Click **Start lesson** and pick the focus player.
5. Do two steps of question → reveal over the video:
   - the video pauses at the moment;
   - you answer;
   - the reveal shows what pros did (the arrows) and what the player did.

## 7. Metrics (30 s)

Open **Settings → Models**. Each model lists its held-out test numbers:
- **Draft:** top-5 hit rate against popularity.
- **Items:** build items and boots against the most-bought items.
- **Predict:** next-action accuracy against "always the most common action" and "same as last minute".

The rehearsal prints the same lines for a slide.

The rehearsal output is derived from GRID data: keep it local and never paste it into the repo, a PR or an issue.

## If something goes wrong

| Symptom | Fix |
|---|---|
| "Models not loaded" banner | Run the train commands above. Check the cache path in Settings. |
| Scout or Review: "No GRID data" | Set the data path in Settings to the `stl-hackathon-2026-grid-starter` clone. |
| Live stays on "Looking for the League client…" | Start the client. The app finds it through the lockfile or the `LeagueClientUx` process. |
| Initials instead of icons | Wait for the sprite download, or use Settings → Champion data → Download. |
