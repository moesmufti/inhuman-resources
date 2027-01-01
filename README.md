<div align="center">

<img src="assets/icon.png" width="96" alt="">

# Inhuman Resources

**Your [T3 Code](https://github.com/pingdotgg/t3code) agents have an office now. You can watch them work.**

An unofficial hobby project. It is not affiliated with, endorsed by, or maintained by T3 Tools, Inc.

A tiny native Mac app for a spare screen. Each thread gets a desk. Its subagents are interns.
The first two sit next to their boss, the next ones float on balloons, and a large team sits together.
Whoever needs you stands up and raises a hand.

<img src="assets/readme/office.gif" width="800" alt="The office with made-up agents: one raises a hand under a warm lamp, interns work together at small desks, one is done and walks to the lounge">

</div>

## Why

T3 Code runs many agents at the same time: Claude, Codex and more, each in its own thread, each
with its own subagents. That is great, until you have twelve of them and no idea which one is
stuck on a question for you.

Inhuman Resources is made for exactly that, and only that. It reads the state of T3 Code on your
Mac and turns it into an office that you understand from the corner of your eye:

- **Who works**, and on what kind of thing.
- **Who needs you.** It is the only bright thing in the room.
- **Who is done**, and if you read the result already.

No labels, no dashboard, no charts. And it is calm on purpose: people type, breathe and take a sip of coffee,
but nothing blinks and nothing jumps.

## Start in one minute

You need a Mac with T3 Code, [Rust](https://rustup.rs) 1.89 or newer, and the command line tools
of Xcode (`xcode-select --install`).

```sh
git clone https://github.com/moesmufti/inhuman-resources
cd inhuman-resources
./app.sh
open "target/Inhuman Resources.app"
```

That is all: there is nothing to set up, and T3 Code needs no plugin and no setting. Drag the app
to Applications and to the Dock if you like it.

No T3 Code at hand? Meet the made-up team:

```sh
cargo run --release -- --demo
```

## Who is who

Put the mouse on somebody to see the title, the account, what it does and for how long. Click, and
T3 Code opens that thread: also the shortest way to who needs you.

<img src="assets/readme/card.png" width="570" alt="A card above a person: the title of the thread, the account, and 'Leads the interns'">

<table>
<tr>
<td width="190" align="center"><img src="assets/readme/needs-you.png" width="160" alt=""></td>
<td><b>Needs you.</b> The thread has a question. This person stands in a warm light with a hand up until you answer.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/interns.png" width="170" alt=""></td>
<td><b>Works.</b> One person per thread, and the shirt has the colour of its account in T3 Code. The monitor shows the kind of work: a terminal, an editor, files, a web page, a chat with you, a tool, a video call with the interns, a disk cleaner when it makes its context smaller, a screen saver when it thinks, and Pong when it waits. A laptop has a sticker for it on its back. <b>Small teams.</b> The first two interns take a chair next to their boss, with a laptop or a paper. When one of them needs you, its laptop has the question mark. When there are more, the others float on a balloon in the colour of their account. The string leads to the boss, who can also be an intern. Who is done leaves a paper on the desk, and a balloon pops. If the work fails, there is no paper, and a balloon turns grey and flies away.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/crowd.png" width="170" alt=""></td>
<td><b>Large teams.</b> When the seventh intern arrives, the team gets small desks beside its leader. The rug shows who belongs together. Put the mouse on any intern to see their work. The team keeps its desks until only four interns remain.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/done.png" width="120" alt=""></td>
<td><b>Done, and you did not look yet.</b> A bit of confetti, a walk to the lounge, and a green check until you read the result.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/break.png" width="120" alt=""></td>
<td><b>Done, and you read it.</b> Free time: ping-pong, the piano, a racing simulator, the television, the fish or the coffee.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/failed.png" width="95" alt=""></td>
<td><b>Failed.</b> A private rain cloud.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/nap.png" width="110" alt=""></td>
<td><b>Out of tokens.</b> The account hit its usage limit, so the thread sleeps until the limit ends.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/cat.png" width="130" alt=""></td>
<td><b>A cat on a robot vacuum cleaner.</b> It means a cat on a robot vacuum cleaner.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/waits.png" width="160" alt=""></td>
<td><b>The cat sits next to somebody.</b> That one waits for you the longest, and for more than 10 minutes. After your answer the cat goes to the next one, or back to its robot.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/cuckoo.png" width="100" alt=""></td>
<td><b>The bird is out of the clock.</b> A scheduled task of T3 Code on this Mac started in the last minute.</td>
</tr>
<tr>
<td width="190" align="center"><img src="assets/readme/homes.png" width="150" alt=""></td>
<td><b>Bright windows in the city.</b> In the dark, one for each thread that you snoozed: those people are at home.</td>
</tr>
</table>

A large team is alive, but softly. Now and then two neighbours turn to each other and talk: who has a
hand up has the word. Others rest the head on a hand, or drink some coffee. It means nothing, so you can
ignore it. Who needs you does not join.

<img src="assets/readme/team.gif" width="496" alt="A large team at small desks beside its leader: two neighbours turn to each other and talk in turns, while the others work">

People go home when you settle the thread in T3 Code, or after 4 hours. A thread that you snooze goes
home too. It comes back when the time is over, or when T3 Code wakes it for something new.

## Batteries in the lounge

<img src="assets/readme/batteries.png" width="600" alt="The blue account has 34% of its Fable allowance left with 43% of the week to go. The pace is fast.">

Each account has a small charging dock in its shirt colour. The short battery shows the five-hour
limit. The taller one shows the weekly limit. A gold cap marks the separate weekly limit for Claude
Fable. The tallest battery shows a monthly limit.

The charge shows **how much is left**. The mark beside it shows how much you would have left
at an even pace. If half the week remains, the mark sits halfway up the weekly battery.
An orange mark means you use the allowance too fast.

Put the mouse on a battery to see the figures and local reset times for that account.
As in T3 Code, a difference of up to five percentage points counts as even. Above the target
you use less than planned (Slow), below it you use more (Fast). Without a reset time and a
known duration, the office leaves out the pace mark.

The office reads the last figures in the T3 Code app's local copy of provider settings (IndexedDB),
including linked machines. It never asks a provider for usage. Only reported limits appear.
A reading disappears at its reset or after two hours without an update. Close T3 Code and the
docks disappear too. An account that is signed in on more machines has one dock, with the newest
reading. The office knows it by the provider, the address and the workspace. It never shows the address.

## The whiteboard

<img src="assets/readme/board.png" width="500" alt="A whiteboard with a clock and 1.30B, and below it the sign for infinity and 48.6B. The card says: last 24 hours, all time, and since when.">

The score of the office, in tokens, with all linked machines. Next to the clock: **the last 24
hours**. Next to the ∞: **all time**. Put the mouse on the board to see since when. As on the Usage
page of T3 Code, a token that comes from the cache counts too.

T3 Code counts the tokens when you open its Usage page. The board starts with that count, and adds
each turn of a thread on this Mac when it ends. So the board comes after your first visit to that
page. A new visit adds the rest, such as the work outside T3 Code. The board does not count
OpenCode and Antigravity on this Mac. An account that you removed still counts.

For a linked machine, the board has what the T3 Code app got from it at your last visit to that page:
a number for each day. So its new work comes at your next visit, and of yesterday the board takes the
part that is in the last 24 hours, as if the work of a day goes on all day. An account that two
machines report counts one time. The app keeps these numbers for 30 days at most, so visit the page
once in a while.

T3 Code keeps its count for 92 days, and "all time" starts there. To keep it longer, set
`usageHistoryRetentionDays` in `~/.t3/userdata/settings.json` to more days, or to `"unlimited"`.

## The machines

<img src="assets/readme/machines.png" width="800" alt="The mouse is on the Mac mini on the table: its three people stay bright, and so does the one who needs you. The rest of the office is dark. The card says: Mac mini, linked with this Mac and Old MacBook, 3 at a desk.">

When T3 Code on this Mac is linked with other machines, they stand together on a table in the lounge. This Mac has a
small office on its screen. **A cable is a link.** The small figures are the people who are at a desk there now, in
their shirt colours. A light goes along the cable now and then while somebody works at the other end.

Put the mouse on a machine to see who is there: the others go dark, but who needs you stays bright.

<table>
<tr>
<td width="290" align="center"><img src="assets/readme/machines-linked.png" width="256" alt="Four machines on a table with cables between them"></td>
<td><b>Linked.</b> There is also a cable between two other machines when one of them sent a thread to the other in the
last 30 days. T3 Code does not save such a link on this Mac, so a link that they never used is not visible from here:
send one small task from one to the other, and the cable comes. It goes 30 days after the last one.</td>
</tr>
<tr>
<td align="center"><img src="assets/readme/machines-silent.png" width="256" alt="The laptop on the right is closed, and its cables are still there"></td>
<td><b>No news.</b> The lid is closed or the light is off: nothing came from this machine for 30 minutes, and
there was news from another one. It is off, it sleeps, or this Mac cannot reach it. T3 Code does not say which.</td>
</tr>
<tr>
<td align="center"><img src="assets/readme/machines-ended.png" width="256" alt="The laptop is closed, and the plug of its cable to this Mac is on the floor"></td>
<td><b>The link ended.</b> The plug is on the floor: link the machine again in T3 Code.</td>
</tr>
</table>

There is room for this Mac and four others. A machine without news for 30 days goes away, and a Mac without links has no table.

## It knows what time it is

The sky, the sun on the floor and the clock on the wall follow the real time of day. The sun rises
and sets as in the Netherlands.

| Day | Dusk | Night |
|---|---|---|
| <img src="assets/readme/day.png" alt="The office by day"> | <img src="assets/readme/dusk.png" alt="The office at dusk"> | <img src="assets/readme/night.png" alt="The office at night"> |

And it knows the date. You do not have to do anything:

<table>
<tr>
<td width="50%" valign="top"><img src="assets/readme/spring.png" alt=""><br><b>Spring.</b> Blossom outside, tulips inside. Summer brings an olive tree, autumn brings leaves.</td>
<td width="50%" valign="top"><img src="assets/readme/winter.png" alt=""><br><b>Winter.</b> Snow.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/readme/easter.png" alt=""><br><b>Easter</b>, from Palm Sunday to Easter Monday.</td>
<td width="50%" valign="top"><img src="assets/readme/kingsday.png" alt=""><br><b>King's Day</b>, 27 April (26 April when the 27th is a Sunday), as in the Netherlands.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/readme/halloween.png" alt=""><br><b>Halloween</b>, 24 to 31 October.</td>
<td width="50%" valign="top"><img src="assets/readme/christmas.png" alt=""><br><b>December.</b> A tree and lights.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/readme/newyear.png" alt=""><br><b>New Year</b>, 31 December and 1 January. Slow fireworks in the dark.</td>
<td width="50%" valign="top"><img src="assets/readme/valentine.png" alt=""><br><b>Valentine's Day</b>, 14 February.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src="assets/readme/sinterklaas.png" alt=""><br><b>Sinterklaas</b>, 5 December. A shoe with a carrot stands next to the door.</td>
<td width="50%" valign="top"><img src="assets/readme/drinks.png" alt=""><br><b>Friday</b>, from four o'clock. Beer and <i>bitterballen</i> in the place of the water cooler.</td>
</tr>
</table>

The cat has a hat for most of them.

## Three styles

Choose `Studio`, `Pixel Art` or `Space Station` in the menu `Style`. Press `s` (or ⌘S) for the next one.
The same people do the same things in each of them. The office keeps your choice.

**Studio** is the first one: the film at the top of this page.

**Pixel** is the same office in pixel art, with the racing simulator in the place of the piano, and an arcade.
All interns of a small team float there. Each other picture on this page means the same.

<img src="assets/readme/pixel.gif" width="800" alt="The same office with the same people in pixel art: they work, a large team talks at its small desks, and one is done and walks to the lounge">

**Station** is a space station in orbit, with one view of the Earth behind all decks. Put the mouse on
somebody there too: it is the same card. The work and the screens are the same as in the studio.
This is different:

<img src="assets/readme/station.gif" width="800" alt="The station by day: one person waves before a yellow airlock, small teams float outside on safety lines, and a large team works in a docked module">

| In the office | In the station |
|---|---|
| Needs you: a warm light and a hand up | Waves in the yellow light of an open airlock. The desk makes room, and a small screen shows a question mark |
| A small team at the desk or on balloons | Astronauts outside. Their safety lines come through a ring in the glass, to the hand of the boss |
| The work of an intern fails: it flies away | The line breaks, and the astronaut drifts away |
| A large team on a rug | A module docks. Its edge has the colour of the team |
| Done, and you did not look yet: a green check | Back from a mission: the check is on a flag |
| Done, and you read it: the piano and more | Ping-pong without gravity, alone against half a table or with two, the fish in a ball of water, and more |
| Failed: a private rain cloud | A private meteor shower |
| Out of tokens: sleeps on a chair | Sleeps in a pod until the limit ends |
| Batteries | Tanks of oxygen, with the same marks |
| The whiteboard | A display with the same two figures |
| The machines on a table, with cables | Satellites behind a round glass, with beams between them. Without news the beam is weak, and without a link the satellite drifts |
| Bright windows in the city | Small towns on the night side of the Earth, one for each thread that you snoozed |
| The bird of the clock | A small probe comes out of its hatch at the first post of the window |
| The cat on its robot vacuum cleaner | The same cat, with a fishbowl on its head, on a drone. It sits next to who waits the longest |
| The door | The tunnel on the left. Nobody walks here: they glide |

The Earth follows the real time of day as well, and in the dark it shows its night side. In the winter there
is frost on the glass, with ice crystals outside. In spring and autumn some petals or leaves float around the
plant in the lounge.

<img src="assets/readme/station-night.png" width="800" alt="The station at night, with towns on the dark side of the Earth">

## Show it to somebody

Move the mouse into the window, and two small buttons come up in the corner at the bottom left:

- **The camera** copies a picture of the office.
- **The film** copies a GIF of the next 4 seconds, as sharp and as smooth as the office itself: some megabytes.
  The button is red while it looks, and some seconds longer while it makes the file.

A check mark says that it is on the clipboard: paste it where you want. The card under the mouse and the
buttons are never in it, so it shows no titles of your threads. The whiteboard and the batteries are in it.

## On the lock screen

Lock the Mac, and the office comes in front of the lock screen, on the display that has its window.
So you see from the sofa if somebody needs you.

- It shows no titles there, and it takes no keys and no mouse. A password goes to macOS only.
- On the main display, or when there is only one, the password field is below it: press a key or
  click, and the office goes away for some seconds. On another display it always stays.
- While an agent works, the office keeps the displays on. When nobody works, macOS turns them off
  after the time in System Settings. In the window the office never keeps a display on, so an idle
  Mac still locks.
- Minimize the window when you want the usual lock screen.

## It only looks

- One native program. No browser, no server, no port, no token, no network code, no telemetry.
- T3 Code has no public live feed. So the program reads T3 Code's own state file,
  `~/.t3/userdata/statev2.sqlite`, read-only: at most once per second when T3 Code wrote
  something, and each 30 seconds when it did not. It closes the file after each read. As each
  reader of such a file, SQLite marks its place in the `-shm` file next to it; nothing else is
  written there. From `settings.json` it takes the names and colours of the accounts.
- The threads of a linked machine are not in that file. But the T3 Code app keeps a copy of their
  list for its own start, in `~/Library/Application Support/t3code-v2/IndexedDB`. The office reads
  that copy as plain files. It does not connect to the machine, and it takes the same things:
  titles, states, the names and colours of the accounts, and the tokens of each day.
- For the machines it takes from that copy their name, their kind and the last moment with news, and from a thread
  which machine sent it. The links of this Mac itself are in the state file: the office takes the name, the dates and
  if the last try failed. It does not read the key or the address of a link.
- For the bird of the clock it takes one time from the scheduled tasks: when the last one started.
- For the whiteboard it reads the files in which T3 Code keeps its token count,
  `usage-scan-cache-v23.json` and `usage-cursor-account-cache-v2.json` next to the state file: times
  and numbers, no text. It reads them again only when T3 Code counted again.
- To know if there is a newer version, it reads where `origin/main` is in the git folder that you
  built it from. It does not fetch.
- It takes titles, states and kinds of activity. It does not use the text of prompts, commands,
  files or answers.
- The two buttons for a picture and a film write to the clipboard, and only when you click. Most programs take a
  GIF only as a file, so the last film is also in the temporary folder of macOS, as `Inhuman Resources.gif`.
- It is light: about 30 MB of memory in the pixel style and 60 MB in the other two (more in a large
  window, for a moment when it reads a large token count, and some 100 MB more after a film),
  and about 2% of one processor core while
  agents work. It paints only what changed: 30 times per second when somebody walks or plays, or a balloon comes
  or goes, at most 10 times per second when people only sit and work, and never when nobody can see the
  window.
- The lock screen: macOS has no public call to show a window there. `src/lock.rs` uses private
  calls of the window server. When an update of macOS removes a call, the lock screen stays as it
  is.

## Good to know

- In the window, `f` is full screen and `s` is the next style. The usual keys of a Mac work too.
- A click opens a thread with its `t3code://` link. The program itself changes nothing in T3 Code.
- A parcel next to the door: there is a newer version. Do `git pull` and `./app.sh`, and open the
  new app. The parcel comes after a `git fetch`. T3 Code can do that by itself: see `Git fetch
  interval` in its settings.
- When T3 Code keeps its data in a different folder, set `T3CODE_HOME`, as for T3 Code itself.
- `cargo run --release -- --help` shows how to make a picture without a window, for each date and
  time of day.
- It also shows the threads of your linked machines, as the T3 Code app shows them. The card says
  `on` and the name of the machine. The app must run for this. Such a person can be 10 seconds
  late, and the monitor does not show the kind of work.
- The state file is internal to T3 Code (made for version 0.1.18), so an update of T3 Code can
  change it. The wall of the office then shows the error, and `src/feed.rs` holds the queries.
  The whiteboard has its own query and files in `src/tokens.rs`: it is gone when it cannot read them.
  The copy of the linked machines is internal too: `src/far.rs` reads it, and shows nobody and counts
  no tokens of them when it cannot.
- The font has Latin letters only: the card under the mouse shows no other letters of a title.
- It is made and tested on macOS 27 with an Apple chip. It probably works from macOS 13, but
  nobody tried it there.

## Change it

The program is small: about 20,000 lines of Rust with its tests, and SQLite and macOS do the rest. `AGENTS.md` has
the rules of the house, for people and for agents.

| File | Content |
|---|---|
| `src/main.rs` | The options, and a picture without a window |
| `src/feed.rs` | Reads T3 Code |
| `src/far.rs` | Reads the linked machines, and their tokens |
| `src/feed/peers.rs` | Which machines there are, their links, and if there is news |
| `src/office.rs` | Seats, walks, people, balloons, the card under the mouse |
| `src/room.rs` | Wall, windows, desks, lounge, light |
| `src/battery.rs` | Charging docks, pace marks and usage cards |
| `src/tokens.rs` | Reads the token count of T3 Code |
| `src/board.rs` | The whiteboard and its card |
| `src/shelf.rs` | The table with the machines, and their card |
| `src/screen.rs` | What the monitors show |
| `src/props.rs` | Things on the desks, and the cat |
| `src/people.rs` | How people look, and how they sit and walk |
| `src/motion.rs` | Small movement: a breath, a step, typing, a chat at the benches, a game of ping-pong |
| `src/draw.rs` | Shapes, light and the cards |
| `src/font.rs` | The letters |
| `src/pages.rs` | The picture in memory that macOS shows |
| `src/office/pixel/` | The pixel style: only how it looks |
| `src/office/station.rs`, `src/office/station/` | The space station: how it looks, and the places outside |
| `src/window.rs` | The macOS window |
| `src/share.rs` | The files of a picture and a film |
| `src/lock.rs` | In front of the lock screen |
| `src/season.rs` | The seasons and the feasts |
| `src/demo.rs` | Made-up agents |
| `pictures.sh` | Makes the pictures of this page again |

```sh
cargo test --release
cargo clippy --release
```

## Credits

The idea comes from [Pixel Agents](https://github.com/pixel-agents-hq/pixel-agents) by Pablo De Lucca
(MIT). The art of the studio and of the station is new, and it is made in code. The pixel style uses the furniture,
the people and the table of skin colours of Pixel Agents, some of it changed. Those people are based on
[MetroCity](https://jik-a-4.itch.io/metrocity-free-topdown-character-pack) by JIK-A-4 (CC0).
The rest of the pixel art is made here, and its letters are the classic 5x7 font. See [LICENSE](LICENSE).

This is an unofficial hobby project. It is not a part of T3 Code or Pixel Agents, and it is not
affiliated with, endorsed by, or maintained by T3 Tools, Inc. or the makers of Pixel Agents.
T3 Code is a trademark of T3 Tools, Inc.
