# Contributing

Start with [AGENTS.md](AGENTS.md): it has the rules, the layout, and how to build and test each
part. `tools/setup.sh --check` tells you what your PC is missing. This page adds the rules that
are specific to the bridge.

## The rule for addresses

Everything the bridge knows about the game lives in `bridge/shc-core/src/addresses.rs`, keyed
by game build. An address goes in only once it has been **confirmed**, and its doc comment says
how: a value that followed the screen over time, or game code that reads or writes it. Guesses
stay out of the table (and out of `state`) until they are confirmed.

## How things are found

1. **Value search.** With the agent loaded, `shc scan NAME i32 VALUE`, change the value in game,
   then `shc keep NAME VALUE` (or `changed`, `up`, `down`) until a few candidates remain.
   Confirm the survivor over several changes before trusting it.
2. **Code.** Disassemble the game, index every address constant, and read the code that uses
   a field. Player actions are numbered commands: the UI fills the parameter slots and queues
   the command; the handler table says what each number does. Prefer calling the game's own
   functions (the way the UI does) over writing memory, so the game's rules still apply.

## Rules for commands that change the game

- They run on the game's thread (`gamethread::run`), never on the pipe thread.
- They call `offline()` first, and again on the game thread: the agent never acts in a
  multiplayer game. A game mode is added to `offline_modes` only once it is confirmed offline.
- They go through the same checks the UI uses (placement rules, costs), so a script cannot do
  anything a player could not.
- Nothing in the agent may abort the game process: no `unwrap` on data from the game,
  fallible allocation for anything sized by game data, and every command runs under
  `catch_unwind`.

## Checks

```
cargo test --release -p shc-agent                                  # bridge
cd console && cargo test --release --target x86_64-pc-windows-msvc # console
cd trainer && python3 -m unittest discover -s tests -t .           # trainer
```

CI runs the same three on every push and pull request.
