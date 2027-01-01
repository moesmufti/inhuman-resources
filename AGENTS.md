# Rules for agents in this repo

1. The program only looks. It opens T3 Code's state file read-only, and it has no network code.
   Do not add a server, a port, a hook or a write. For the linked machines it reads the copy
   that the T3 Code app keeps on this Mac, as plain files (`src/far.rs`). A click on somebody only asks
   macOS to open the `t3code://` link of that thread. The two buttons in the corner may write to the clipboard,
   and a film to one file in the temporary folder, only after a click.
2. Do not read the text of prompts, commands, files or answers. Titles, states and kinds are enough.
3. Keep it lean: no new dependency when the standard library, SQLite or macOS can do it.
4. Before you commit: `cargo test --release`, `cargo clippy --release`, and look at
   `cargo run --release -- --demo --shot /tmp/office.png --after 9`, also with `--style pixel` and
   `--style station`.
5. Put no real thread titles in this repo. The pictures in `assets/readme` come from `--demo`:
   `./pictures.sh` makes them again (it needs ffmpeg). Run it when the look of the office changes.
6. A query must use the indexes of T3 Code: its file is large, and the program reads it each second.
   Check a changed query with `EXPLAIN QUERY PLAN` on the real file, read-only. One read takes less
   than 1 ms. `src/feed/door.rs` closes the file after each read, because T3 Code needs it alone at some
   moments, and keeps what SQLite knows. Nothing that stays there may write. It leans on how the SQLite of
   macOS works: run its tests again after an update of macOS. A look at all subagents and snoozed threads
   comes only each 30 seconds (`Known` in `src/feed.rs`).
7. When T3 Code changes its state file, fix the queries and the test tables in `src/feed.rs` and
   `src/tokens.rs` (an error there only hides the whiteboard, or it stops to count new turns), and
   the version in `README.md`. When it changes the copy of the linked machines, fix `src/far.rs`
   (its tokens come from the overviews that the Usage page keeps there).
   The links of this Mac (`peer_environment_links`) and who sent a thread (`delegatedFrom`) are in `src/feed/peers.rs`.
   There `fenced = 1` is a good link, and 0 is an old one that T3 Code calls expired. `last_error` is no end: a machine
   that sleeps gives one too. The links between two other machines are in no file on this Mac (T3 Code 0.1.18 asks for
   them with `peerLinks.names` and does not save the answer), so only a thread proves one.
   Never read `secret_name`, `urls_json` or the text of the error: it has the address.
   When it changes the files with its token count, fix `src/tokens.rs`. Its total must be the sum of all
   days on the Usage page, just after you open that page. Accounts that are gone still count here.
8. When the program is installed in `/Applications`, do this after a change, and after the push (or
   the office shows the parcel of a new version for its own change): run `./app.sh`, stop
   the program, copy the new bundle there with `ditto`, and open it again with
   `env -i HOME="$HOME" PATH=/usr/bin:/bin open -g "/Applications/Inhuman Resources.app"`. A plain
   `open` from an agent gives the program the variables of the thread, and T3 Code stopped such a
   program some minutes after the turn.
9. The office shows things with pictures, not with words. The only text is the card under the mouse,
   an error, the two figures on the whiteboard, and the tooltip of the two buttons in the corner. These
   buttons lie over the picture, and the camera has no mouse: what you share has no buttons and no titles.
   The batteries show levels and pace marks. Keep percentages on the card under the mouse.
10. The office is for the corner of the eye, so it is calm. Nothing blinks, and a game without players is off.
    What always moves is small and soft, it rests in between, and not all people move at the same moment:
    a breath, a look aside, fingers on the keys (`src/motion.rs`). It gets at most 10 pictures per second
    (`Office::slow`), and the 30 are for who walks or plays. Nothing jumps: use `ease` and `drift`. The pictures
    on the screens change about one time per second (`Office::second`). All that a painter reads must be in
    the key of its `Canvas::same`, also a small movement. The colours
    are soft: `draw::tone` does that for the colour of an account. Only who needs you is bright, and
    nothing else in the room is amber. Paint a thing that never moves in `room::paint`
    or `station::room`: `Canvas::again` paints only the parts where a shape or the light changed.
11. On the lock screen: no titles, no keys, no mouse. On the main display, which is also the only one
    when there is one, the office goes away when somebody presses a key or clicks: nothing may hide
    the password field from who wants to unlock the Mac. On another display it stays.
    `lock::locked` is the safety net: when macOS says that it is open again, the office goes back to
    its window, also when the message about that got lost. The program keeps the displays on only
    on the lock screen and only while somebody works: it must never stop the lock of an idle Mac.
12. `src/season.rs` decides all that depends on the date. A new feast is a date and some small art there,
    and at most one thing in the lounge. The drinks on Friday take the place of the water cooler, so that
    they go together with each feast. Look at it with `--demo --shot FILE.png --date 2027-03-28`.
13. The cat goes to who waits for you the longest, after 10 minutes. The bright windows in the city are
    the snoozed threads, and the bird of the clock is a routine that starts. In the station these are the
    towns on the night side of the Earth, and the probe. Keep these meanings: do not use the cat, a bright
    window, a town, the bird or the probe for something else.
    On the table with the machines a cable is a link, a closed lid is no news, a plug on the floor is a link that ended,
    and a figure is somebody at a desk there. In the station these are a beam, a weak beam, a satellite that drifts, and
    an astronaut. `src/shelf.rs` decides this one time, for all styles. With the mouse on a machine the others go dark,
    but never who needs you.
    A chat, a hand at the head or a mug at the benches (`Bench` in `src/motion.rs`) means nothing: there is
    at most one chat in a row, most of the team just works, and who needs you does not join.
14. There are three styles: `studio` (the first one), `pixel` and `station`. Who is where, and what that
    means, is one time in `src/office.rs`, for all. `src/office/pixel/` only paints, and so do
    `src/room.rs`, `src/people.rs`, `src/screen.rs` and `src/props.rs` for the studio, and
    `src/office/station.rs` with `src/office/station/` for the station. That one also has the places that only
    the station has: outside the glass, at an airlock and in the tunnel. The station uses the people and the
    screens of the studio, so look at both when you change these. A new meaning needs a picture in each.
    Only in the studio the first two interns sit next to their boss (`help` and `beside` in `src/office.rs`).
    The four chairs at a table for two just fit: look at all of them when you change one.
    `assets/people` and `assets/office` are only for the pixel style and are not ours: keep the credits in
    `README.md` and `LICENSE`. Make the art of the studio and of the station in code.
15. In the station nobody and nothing outside is in front of a post, a wall, a desk or a person:
    `station::outside` gives the places, and `before_glass` has all that is in front of the glass. A line
    comes in only through its ring, and it ends in the hand of the boss. Only the hands of who needs you are
    not free: then the ring is next to the airlock, and the line ends there. The clouds are slow to calculate:
    `Ground` keeps them until the window gets another shape.
16. Leave threads for this project open. Do not settle them automatically.
