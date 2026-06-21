// chip8.rs
//
// This is the "virtual machine" itself: memory, registers, and the
// fetch -> decode -> execute loop. Every other emulator you build later
// (NES, x86...) is the same three steps, just with bigger instruction sets.

use std::time::{SystemTime, UNIX_EPOCH};

pub const SCREEN_WIDTH: usize = 64;
pub const SCREEN_HEIGHT: usize = 32;
const MEMORY_SIZE: usize = 4096;
const NUM_REGISTERS: usize = 16;
const STACK_SIZE: usize = 16;
const NUM_KEYS: usize = 16;
const FONTSET_START: usize = 0x50; // conventional spot to store the font
const PROGRAM_START: usize = 0x200; // almost all CHIP-8 programs assume this

// The built-in font: 16 characters (0-F), 5 bytes each, 4x5 pixels.
// Games use this to draw hex digits (e.g. score counters) via the FX29 opcode.
#[rustfmt::skip]
const FONTSET: [u8; 80] = [
    0xF0, 0x90, 0x90, 0x90, 0xF0, // 0
    0x20, 0x60, 0x20, 0x20, 0x70, // 1
    0xF0, 0x10, 0xF0, 0x80, 0xF0, // 2
    0xF0, 0x10, 0xF0, 0x10, 0xF0, // 3
    0x90, 0x90, 0xF0, 0x10, 0x10, // 4
    0xF0, 0x80, 0xF0, 0x10, 0xF0, // 5
    0xF0, 0x80, 0xF0, 0x90, 0xF0, // 6
    0xF0, 0x10, 0x20, 0x40, 0x40, // 7
    0xF0, 0x90, 0xF0, 0x90, 0xF0, // 8
    0xF0, 0x90, 0xF0, 0x10, 0xF0, // 9
    0xF0, 0x90, 0xF0, 0x90, 0x90, // A
    0xE0, 0x90, 0xE0, 0x90, 0xE0, // B
    0xF0, 0x80, 0x80, 0x80, 0xF0, // C
    0xE0, 0x90, 0x90, 0x90, 0xE0, // D
    0xF0, 0x80, 0xF0, 0x80, 0xF0, // E
    0xF0, 0x80, 0xF0, 0x80, 0x80, // F
];

pub struct Chip8 {
    memory: [u8; MEMORY_SIZE],
    v: [u8; NUM_REGISTERS], // general purpose registers V0..VF
    i: u16,                 // index register, mostly holds memory addresses
    pc: u16,                // program counter
    stack: [u16; STACK_SIZE],
    sp: u8,
    delay_timer: u8,
    sound_timer: u8,
    pub keypad: [bool; NUM_KEYS],
    pub display: [bool; SCREEN_WIDTH * SCREEN_HEIGHT],
    pub draw_flag: bool,
    // FX0A ("wait for a key") needs to pause execution until a key is
    // pressed. We track that with this instead of literally blocking,
    // since blocking would freeze the window/event loop too.
    pub waiting_for_key: Option<u8>,
    rng_state: u32, // seed for our own tiny PRNG, used by CXNN
}

impl Chip8 {
    pub fn new() -> Self {
        let mut memory = [0u8; MEMORY_SIZE];
        memory[FONTSET_START..FONTSET_START + FONTSET.len()].copy_from_slice(&FONTSET);

        Self {
            memory,
            v: [0; NUM_REGISTERS],
            i: 0,
            pc: PROGRAM_START as u16,
            stack: [0; STACK_SIZE],
            sp: 0,
            delay_timer: 0,
            sound_timer: 0,
            keypad: [false; NUM_KEYS],
            display: [false; SCREEN_WIDTH * SCREEN_HEIGHT],
            draw_flag: false,
            waiting_for_key: None,
            rng_state: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0xDEADBEEF)
                .max(1), // xorshift can't start at 0
        }
    }

    /// A tiny xorshift32 PRNG. Not cryptographically anything, but it's
    /// exactly the kind of "good enough" randomness old game hardware
    /// actually used (real CHIP-8 didn't have a true RNG either).
    fn next_random_byte(&mut self) -> u8 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        (x & 0xFF) as u8
    }

    pub fn load_rom(&mut self, rom: &[u8]) {
        let end = PROGRAM_START + rom.len();
        assert!(end <= MEMORY_SIZE, "ROM too large for CHIP-8 memory");
        self.memory[PROGRAM_START..end].copy_from_slice(rom);
    }

    /// Call this at 60Hz, independent of how many instructions you run per frame.
    pub fn tick_timers(&mut self) {
        if self.delay_timer > 0 {
            self.delay_timer -= 1;
        }
        if self.sound_timer > 0 {
            self.sound_timer -= 1;
        }
    }

    pub fn is_sound_playing(&self) -> bool {
        self.sound_timer > 0
    }

    /// Called from main.rs once a key is detected while we're paused on
    /// FX0A. Stores the pressed key into the destination register and
    /// un-pauses the CPU.
    pub fn resume_after_keypress(&mut self, dest_register: u8, key_value: u8) {
        self.v[dest_register as usize] = key_value;
        self.waiting_for_key = None;
    }

    /// Run exactly one instruction: fetch, decode, execute.
    pub fn cycle(&mut self) {
        // If we're paused waiting for a keypress (FX0A), don't fetch
        // anything new. main.rs checks the keypad and clears this itself.
        if self.waiting_for_key.is_some() {
            return;
        }

        let opcode = self.fetch();
        self.pc += 2; // by default the next instruction follows immediately
        self.execute(opcode);
    }

    fn fetch(&self) -> u16 {
        let hi = self.memory[self.pc as usize] as u16;
        let lo = self.memory[self.pc as usize + 1] as u16;
        (hi << 8) | lo
    }

    fn execute(&mut self, opcode: u16) {
        // Split the 16-bit opcode into nibbles, the standard way every
        // CHIP-8 reference describes instructions: e.g. "8XY4" means
        // the first nibble is 8, X and Y select registers, last is 4.
        let nibbles = (
            (opcode & 0xF000) >> 12,
            (opcode & 0x0F00) >> 8,
            (opcode & 0x00F0) >> 4,
            opcode & 0x000F,
        );
        let x = nibbles.1 as usize;
        let y = nibbles.2 as usize;
        let n = nibbles.3 as u8;
        let nn = (opcode & 0x00FF) as u8;
        let nnn = opcode & 0x0FFF;

        match nibbles {
            (0x0, 0x0, 0xE, 0x0) => {
                // 00E0: CLS - clear the screen
                self.display = [false; SCREEN_WIDTH * SCREEN_HEIGHT];
                self.draw_flag = true;
            }
            (0x0, 0x0, 0xE, 0xE) => {
                // 00EE: RET - return from subroutine
                self.sp -= 1;
                self.pc = self.stack[self.sp as usize];
            }
            (0x1, _, _, _) => {
                // 1NNN: JP addr
                self.pc = nnn;
            }
            (0x2, _, _, _) => {
                // 2NNN: CALL addr
                self.stack[self.sp as usize] = self.pc;
                self.sp += 1;
                self.pc = nnn;
            }
            (0x3, _, _, _) => {
                // 3XNN: skip next instruction if Vx == NN
                if self.v[x] == nn {
                    self.pc += 2;
                }
            }
            (0x4, _, _, _) => {
                // 4XNN: skip next instruction if Vx != NN
                if self.v[x] != nn {
                    self.pc += 2;
                }
            }
            (0x5, _, _, 0x0) => {
                // 5XY0: skip next instruction if Vx == Vy
                if self.v[x] == self.v[y] {
                    self.pc += 2;
                }
            }
            (0x6, _, _, _) => {
                // 6XNN: Vx = NN
                self.v[x] = nn;
            }
            (0x7, _, _, _) => {
                // 7XNN: Vx += NN (wraps, no carry flag set)
                self.v[x] = self.v[x].wrapping_add(nn);
            }
            (0x8, _, _, 0x0) => self.v[x] = self.v[y], // 8XY0: Vx = Vy
            (0x8, _, _, 0x1) => self.v[x] |= self.v[y], // 8XY1: Vx |= Vy
            (0x8, _, _, 0x2) => self.v[x] &= self.v[y], // 8XY2: Vx &= Vy
            (0x8, _, _, 0x3) => self.v[x] ^= self.v[y], // 8XY3: Vx ^= Vy
            (0x8, _, _, 0x4) => {
                // 8XY4: Vx += Vy, VF = carry
                let (sum, carry) = self.v[x].overflowing_add(self.v[y]);
                self.v[x] = sum;
                self.v[0xF] = carry as u8;
            }
            (0x8, _, _, 0x5) => {
                // 8XY5: Vx -= Vy, VF = NOT borrow
                let (diff, borrow) = self.v[x].overflowing_sub(self.v[y]);
                self.v[x] = diff;
                self.v[0xF] = !borrow as u8;
            }
            (0x8, _, _, 0x6) => {
                // 8XY6: Vx >>= 1, VF = bit shifted out
                self.v[0xF] = self.v[x] & 0x1;
                self.v[x] >>= 1;
            }
            (0x8, _, _, 0x7) => {
                // 8XY7: Vx = Vy - Vx, VF = NOT borrow
                let (diff, borrow) = self.v[y].overflowing_sub(self.v[x]);
                self.v[x] = diff;
                self.v[0xF] = !borrow as u8;
            }
            (0x8, _, _, 0xE) => {
                // 8XYE: Vx <<= 1, VF = bit shifted out
                self.v[0xF] = (self.v[x] & 0x80) >> 7;
                self.v[x] <<= 1;
            }
            (0x9, _, _, 0x0) => {
                // 9XY0: skip next instruction if Vx != Vy
                if self.v[x] != self.v[y] {
                    self.pc += 2;
                }
            }
            (0xA, _, _, _) => self.i = nnn, // ANNN: I = NNN
            (0xB, _, _, _) => self.pc = nnn + self.v[0] as u16, // BNNN: jump to NNN + V0
            (0xC, _, _, _) => {
                // CXNN: Vx = random byte AND NN
                let r = self.next_random_byte();
                self.v[x] = r & nn;
            }
            (0xD, _, _, _) => self.draw_sprite(x, y, n), // DXYN: draw sprite
            (0xE, _, 0x9, 0xE) => {
                // EX9E: skip next instruction if key Vx is pressed
                if self.keypad[self.v[x] as usize] {
                    self.pc += 2;
                }
            }
            (0xE, _, 0xA, 0x1) => {
                // EXA1: skip next instruction if key Vx is NOT pressed
                if !self.keypad[self.v[x] as usize] {
                    self.pc += 2;
                }
            }
            (0xF, _, 0x0, 0x7) => self.v[x] = self.delay_timer, // FX07
            (0xF, _, 0x0, 0xA) => {
                // FX0A: wait for a keypress, store it in Vx.
                // Implemented as a pause flag; main.rs resumes us.
                self.waiting_for_key = Some(x as u8);
            }
            (0xF, _, 0x1, 0x5) => self.delay_timer = self.v[x], // FX15
            (0xF, _, 0x1, 0x8) => self.sound_timer = self.v[x], // FX18
            (0xF, _, 0x1, 0xE) => self.i = self.i.wrapping_add(self.v[x] as u16), // FX1E
            (0xF, _, 0x2, 0x9) => {
                // FX29: I = address of the hex sprite for digit Vx
                self.i = (FONTSET_START as u16) + (self.v[x] as u16) * 5;
            }
            (0xF, _, 0x3, 0x3) => {
                // FX33: store the binary-coded decimal of Vx at I, I+1, I+2
                let val = self.v[x];
                self.memory[self.i as usize] = val / 100;
                self.memory[self.i as usize + 1] = (val / 10) % 10;
                self.memory[self.i as usize + 2] = val % 10;
            }
            (0xF, _, 0x5, 0x5) => {
                // FX55: dump V0..=Vx into memory starting at I
                for reg in 0..=x {
                    self.memory[self.i as usize + reg] = self.v[reg];
                }
            }
            (0xF, _, 0x6, 0x5) => {
                // FX65: load V0..=Vx from memory starting at I
                for reg in 0..=x {
                    self.v[reg] = self.memory[self.i as usize + reg];
                }
            }
            _ => {
                eprintln!("Unimplemented opcode: {:#06X}", opcode);
            }
        }
    }

    /// DXYN: draw an N-byte-tall sprite stored at I, at position (Vx, Vy).
    /// Each byte is one row, 8 pixels wide, drawn via XOR onto the screen
    /// (so drawing the same sprite twice erases it - games rely on this).
    /// VF is set to 1 if any pixel was switched off (a "collision").
    fn draw_sprite(&mut self, x_reg: usize, y_reg: usize, height: u8) {
        let x0 = self.v[x_reg] as usize % SCREEN_WIDTH;
        let y0 = self.v[y_reg] as usize % SCREEN_HEIGHT;
        self.v[0xF] = 0;

        for row in 0..height as usize {
            let sprite_byte = self.memory[self.i as usize + row];
            let py = y0 + row;
            if py >= SCREEN_HEIGHT {
                break; // classic CHIP-8 clips at the bottom edge
            }
            for col in 0..8 {
                let sprite_pixel = (sprite_byte >> (7 - col)) & 1;
                if sprite_pixel == 0 {
                    continue;
                }
                let px = x0 + col;
                if px >= SCREEN_WIDTH {
                    continue; // clip at the right edge
                }
                let idx = py * SCREEN_WIDTH + px;
                if self.display[idx] {
                    self.v[0xF] = 1; // we're about to turn an on pixel off
                }
                self.display[idx] ^= true;
            }
        }
        self.draw_flag = true;
    }
}
