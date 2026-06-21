# CHIP-8 Emulator (Rust)

A from-scratch CHIP-8 virtual machine: it really does fetch, decode, and
execute the original 1970s instruction set. This is step 1 of the roadmap
toward eventually building an x86 emulator.

## Run it

```
cargo run -- roms/ibm_logo.ch8     # the classic first test (just draws a logo)
cargo run -- roms/test_opcode.ch8  # opcode test suite - prints PASS/FAIL on screen
cargo run -- roms/tank.ch8         # an actual playable homebrew game
cargo run -- roms/outlaw.ch8       # another playable homebrew game
```

A window will open running the program. Press `Escape` to quit.

## Controls

CHIP-8 originally had a 16-key hex keypad. It's mapped onto your keyboard
like this:

```
CHIP-8 keypad      Your keyboard
1 2 3 C             1 2 3 4
4 5 6 D     -->      Q W E R
7 8 9 E              A S D F
A 0 B F               Z X C V
```

Different games use different keys for movement/action - check each game's
page on the [CHIP-8 Community Archive](https://johnearnest.github.io/chip8Archive/)
gallery for specific controls (tank.ch8 and outlaw.ch8 are both there).

## How it's built

- `src/chip8.rs` - the actual virtual machine: 4KB of memory, 16 registers,
  a stack, two timers, and the `execute()` function that implements all 35
  classic CHIP-8 opcodes.
- `src/main.rs` - everything outside the CPU: opens a window, reads the
  keyboard, runs the CPU at a controlled speed (~660 instructions/sec,
  configurable via `INSTRUCTIONS_PER_FRAME`), and draws the 64x32
  monochrome display scaled up onto screen.

The split matters: `chip8.rs` has zero knowledge of windows or keyboards.
That's the same separation real hardware has (CPU vs. peripherals), and
it's also exactly the part of the code you'll reuse the least when you move
to a different system later - everything in `main.rs` is the part that
changes per-platform.

## About the ROMs

- `ibm_logo.ch8` and `test_opcode.ch8` are from the
  [chip8-test-suite](https://github.com/Timendus/chip8-test-suite) (GPLv3,
  free to use/share) - these are diagnostic programs, not games, written
  specifically to help emulator authors find bugs.
- `tank.ch8` and `outlaw.ch8` are homebrew games from the
  [CHIP-8 Community Archive](https://github.com/JohnEarnest/chip8Archive),
  released under CC0 (public domain) by their authors specifically so
  people can freely use them in projects exactly like this one.

None of these are copyrighted commercial ROMs - everything here is legally
clean to run, share, and even modify.

## Roadmap (where to go from here)

1. **CHIP-8 (you are here)** - fetch/decode/execute loop, registers, a
   stack, simple graphics.
2. **Space Invaders on the Intel 8080** - your first real historic arcade
   CPU. Small instruction set, huge amount of documentation.
3. **NES (6502 CPU)** - the most well-documented "serious" emulator
   project, with a large hobbyist community.
4. **x86 (starting with 8086 real mode / DOS programs)** - test using QEMU
   or Bochs before attempting a real bootloader.

Each step is roughly the same shape as this one: a CPU module that knows
nothing about the outside world, and a thin platform layer around it.

## Ideas to extend this before moving on

- Implement the missing `Unimplemented opcode` path properly (there
  shouldn't be any left if you run the full test suite!)
- Add a simple debugger: print the register state and current opcode each
  cycle, gated behind a `--debug` flag.
- Add a "turbo" key to temporarily speed up `INSTRUCTIONS_PER_FRAME`.
- Replace the terminal-bell beep with a real square-wave tone (this is a
  good excuse to try the `rodio` or `cpal` crate).
- Try implementing SCHIP (Super CHIP-8), a small 1990s extension with a
  higher resolution mode - it's a gentle next step up in complexity before
  jumping to a totally different CPU.
