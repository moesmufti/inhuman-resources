# Inhuman Resources

A pixel office that shows every agent that works in T3 Code on this Mac. Put it on a spare
screen and see at a glance who works, who waits for you, and who is done.

![The office with made-up agents](assets/office.png)

There are no labels: the picture tells the story. Put the mouse on somebody to see the title, the
account and what it does.

| You see | It means |
|---|---|
| A person at a desk | A thread that works. The shirt has the colour of its account in T3 Code. |
| The monitor | What it does: a terminal, an editor, a list of files, a web page, a chat with you, the bars of a tool, a video call with the interns, a disk cleaner when it makes its context smaller, a screen saver when it thinks, and Pong when it waits |
| A person that stands and waves, with a yellow `!` in a yellow light | The thread has a question for you |
| An intern on a balloon, tied to that person | A subagent. The balloon has the colour of the account that it uses. |
| An intern tied to an intern | A subagent of a subagent |
| The balloon pops, the intern drops a paper on the desk | The subagent is done |
| The balloon turns gray and flies away | The subagent failed or was stopped |
| A bit of confetti | A thread is done |
| In the lounge with a green check | The result waits for you |
| In the lounge at ping-pong, the arcade, the driving simulator or the coffee | You read the result |
| A rain cloud above the head | The thread failed |
| `zzz` | The thread waits for the usage limit of its account |
| `+2` on the door or at the balloons | Two more that do not fit. The ones that you must see come first. |
| The sky, the sun on the floor and the clock | The time of day, with the sun of the Netherlands |
| A cat on a robot vacuum cleaner | A cat on a robot vacuum cleaner. Its hat depends on the date. |

People go home when you settle the thread in T3 Code, or after 4 hours.

The date changes the office by itself:

| When | You see |
|---|---|
| Winter, spring, summer, autumn | Snow, blossom or leaves outside, tulips in spring, a parasol in summer |
| 31 December and 1 January | Slow fireworks in the dark, next to the tree |
| 14 February | Hearts and roses |
| Palm Sunday to Easter Monday | Eggs on the wall and on branches |
| King's Day: 27 April, or 26 April when the 27th is a Sunday | Orange flags and tulips |
| 24 to 31 October | Pumpkins and ghosts for Halloween |
| December | A tree and lights |

## Use

You need a Mac with [T3 Code](https://github.com/pingdotgg/t3code), Rust 1.89 or newer, and the
command line tools of Xcode (`xcode-select --install`). There is no download: you build it.

```sh
./app.sh                        # builds target/Inhuman Resources.app
cargo run --release             # or run it directly
cargo run --release -- --demo   # made-up agents, also without T3 Code
cargo run --release -- --help   # make a picture: size, date, time of day
```

In the window: `f` is full screen. When T3 Code keeps its data in a different folder, set
`T3CODE_HOME`, as for T3 Code itself.

It is made and tested on macOS 27 with an Apple chip. It probably works from macOS 13, but nobody
tried it there.

Lock the Mac, and the office comes in front of the lock screen, on the display that has its window. It
shows no titles there. On the main display, or when there is only one, the password field is below it:
press a key or click, and the office goes away for some seconds. On another display it always stays.
While an agent works, the office keeps the displays on there. When nobody works, macOS turns them
off after the time in System Settings. In the window the office never keeps a display on, so an idle
Mac still locks. Minimize the window when you want the usual lock screen.

## How it works

- One native program for macOS. No browser, no server, no port, no token, no network code.
- T3 Code has no public live feed. So the program reads T3 Code's own state file,
  `~/.t3/userdata/statev2.sqlite`, read-only: at most once per second when T3 Code wrote
  something, and each 30 seconds when it did not. It closes the file after each read. As each
  reader of such a file, SQLite marks its place in the `-shm` file next to it; nothing else is
  written. From `settings.json` it takes the names and colours of the accounts.
- It takes titles, states and kinds of activity. It does not use the text of prompts, commands,
  files or answers.
- It paints a small picture, and macOS scales it up. 12 times per second when somebody walks or a
  balloon comes or goes, 2 times per second in a calm office (4 with the mouse in the window), and
  never when nobody can see the window.
- The lock screen: macOS has no public call to show a window there. `src/lock.rs` uses private calls of
  the window server. The window gets no keys and no mouse, so a password goes to macOS only. When an
  update of macOS removes a call, the lock screen stays as it is.

Limits: it shows the threads of this Mac only, not those of a linked T3 Code machine. The state
file is internal to T3 Code (made for version 0.1.14), so an update can change it. The wall of the
office then shows the error; `src/feed.rs` holds all the queries. The font has Latin letters only:
the card under the mouse shows no other letters of a title.

| File | Content |
|---|---|
| `src/main.rs` | The options, and a picture without a window |
| `src/feed.rs` | Reads T3 Code |
| `src/office.rs` | Seats, walks, people, balloons, the card under the mouse |
| `src/room.rs` | Wall, windows, desks, lounge, light |
| `src/screen.rs` | What the monitors show |
| `src/props.rs` | Things on the desks, and the cat |
| `src/draw.rs` | Pixels, font, how people look |
| `src/window.rs` | The macOS window |
| `src/lock.rs` | In front of the lock screen |
| `src/season.rs` | The seasons and the feasts |
| `src/demo.rs` | Made-up agents |

## Credits

The idea, the people and the furniture come from
[Pixel Agents](https://github.com/pixel-agents-hq/pixel-agents) by Pablo De Lucca (MIT). Its people
are based on [MetroCity](https://jik-a-4.itch.io/metrocity-free-topdown-character-pack) by JIK-A-4
(CC0). The code here is new, except for the table of skin colours. See [LICENSE](LICENSE).

This is a hobby project. It is not a part of T3 Code or Pixel Agents, and their makers did not
approve it.
