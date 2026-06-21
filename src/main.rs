// main.rs
//
// This is the "outside world" layer: opens a window, reads the keyboard,
// runs the CPU at a controlled speed, and draws the result. The chip8.rs
// file knows nothing about windows or keyboards - that separation is
// deliberate and is exactly how real emulators (and real computers) are
// structured: CPU/memory vs. peripherals.

mod chip8;

use chip8::{Chip8, SCREEN_HEIGHT, SCREEN_WIDTH};
use minifb::{Key, Window, WindowOptions};
use std::env;
use std::fs;

const SCALE: usize = 12; // each CHIP-8 pixel becomes a SCALE x SCALE block
const WINDOW_WIDTH: usize = SCREEN_WIDTH * SCALE;
const WINDOW_HEIGHT: usize = SCREEN_HEIGHT * SCALE;
const INSTRUCTIONS_PER_FRAME: u32 = 11; // ~660Hz CPU speed at 60fps, a comfortable default

// Standard CHIP-8 keypad layout, mapped onto a normal keyboard the way
// most emulators do it:
//   CHIP-8:        Keyboard:
//   1 2 3 C        1 2 3 4
//   4 5 6 D   ->   Q W E R
//   7 8 9 E        A S D F
//   A 0 B F        Z X C V
const KEYMAP: [(Key, usize); 16] = [
    (Key::Key1, 0x1), (Key::Key2, 0x2), (Key::Key3, 0x3), (Key::Key4, 0xC),
    (Key::Q, 0x4),    (Key::W, 0x5),    (Key::E, 0x6),    (Key::R, 0xD),
    (Key::A, 0x7),    (Key::S, 0x8),    (Key::D, 0x9),    (Key::F, 0xE),
    (Key::Z, 0xA),    (Key::X, 0x0),    (Key::C, 0xB),    (Key::V, 0xF),
];

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: {} <path-to-rom>", args[0]);
        eprintln!("Try: cargo run -- roms/ibm_logo.ch8");
        std::process::exit(1);
    }

    let rom = fs::read(&args[1]).unwrap_or_else(|e| {
        eprintln!("Failed to read ROM '{}': {}", args[1], e);
        std::process::exit(1);
    });

    let mut chip8 = Chip8::new();
    chip8.load_rom(&rom);

    let mut window = Window::new(
        "CHIP-8 Emulator",
        WINDOW_WIDTH,
        WINDOW_HEIGHT,
        WindowOptions::default(),
    )
    .expect("Failed to open window");

    // Cap updates at 60fps so timers and game speed are consistent
    // instead of running as fast as the CPU possibly can.
    window.set_target_fps(60);

    let mut frame_buffer = vec![0u32; WINDOW_WIDTH * WINDOW_HEIGHT];

    while window.is_open() && !window.is_key_down(Key::Escape) {
        // Update the keypad state from whatever's physically held down.
        for (key, chip8_key) in KEYMAP.iter() {
            chip8.keypad[*chip8_key] = window.is_key_down(*key);
        }

        // If we were paused on FX0A, check whether a key showed up.
        if let Some(dest_reg) = chip8.waiting_for_key {
            if let Some((_, chip8_key)) = KEYMAP.iter().find(|(k, _)| window.is_key_down(*k)) {
                chip8.resume_after_keypress(dest_reg, *chip8_key as u8);
            }
        } else {
            for _ in 0..INSTRUCTIONS_PER_FRAME {
                chip8.cycle();
            }
        }

        chip8.tick_timers();

        if chip8.is_sound_playing() {
            print!("\x07"); // terminal bell as a stand-in for real audio
        }

        if chip8.draw_flag {
            render(&chip8, &mut frame_buffer);
            chip8.draw_flag = false;
        }

        window
            .update_with_buffer(&frame_buffer, WINDOW_WIDTH, WINDOW_HEIGHT)
            .unwrap();
    }
}

/// Blow up the 64x32 monochrome CHIP-8 display into the scaled RGB buffer
/// minifb expects (0x00RRGGBB packed into a u32).
fn render(chip8: &Chip8, frame_buffer: &mut [u32]) {
    const ON: u32 = 0x00E0E0E0; // light grey "phosphor" pixel
    const OFF: u32 = 0x00101010; // near-black background

    for y in 0..SCREEN_HEIGHT {
        for x in 0..SCREEN_WIDTH {
            let color = if chip8.display[y * SCREEN_WIDTH + x] {
                ON
            } else {
                OFF
            };
            for sy in 0..SCALE {
                let row = (y * SCALE + sy) * WINDOW_WIDTH;
                for sx in 0..SCALE {
                    frame_buffer[row + x * SCALE + sx] = color;
                }
            }
        }
    }
}
