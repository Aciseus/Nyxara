//! Puts a function of ours in the place of another one, which can still be called. The first instructions of the other one
//! move to a new place, and a jump takes theirs:
//!
//! ```text
//! the function              near it
//! jmp near ───────────────> jmp ours
//! the rest <─────────────── its first instructions, jmp back     <- `original`
//! ```

use iced_x86::{BlockEncoder, BlockEncoderOptions, Code, Decoder, DecoderOptions, FlowControl, Instruction, InstructionBlock};
use nyxara_mods::memory;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, GetThreadContext, SetThreadContext, CONTEXT, CONTEXT_CONTROL_AMD64};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
use windows_sys::Win32::System::Memory::{VirtualAlloc, VirtualProtect, VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_FREE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_SET_CONTEXT, THREAD_SUSPEND_RESUME,
};

/// A jump that takes up little room, to a place at most 2 GB away.
const JUMP: usize = 5;
/// A new place in memory is this large at least.
const ROOM: usize = 1 << 16;
/// Where the moved instructions are in it. The jump to our function comes before them.
const MOVED: usize = 16;

pub struct Detour {
    target: usize,
    near: usize,
    /// Where each moved instruction was, counted from the start of the function, and where it is now.
    moved: Vec<(usize, usize)>,
    /// How long they were together.
    length: usize,
    /// Calls the function as it was.
    pub original: usize,
}

impl Detour {
    /// Gets everything ready. Nothing changes for the function before `put`.
    pub fn new(target: usize, ours: usize) -> Result<Self, String> {
        let (instructions, length) = first_instructions(target)?;
        let near = room_near(target).ok_or("there is no free memory near it")?;
        let mut block = instructions.clone();
        if !ends(instructions.last().unwrap()) {
            block.push(Instruction::with_branch(Code::Jmp_rel32_64, (target + length) as u64).map_err(|error| error.to_string())?);
        }
        let block = InstructionBlock::new(&block, (near + MOVED) as u64);
        let options = BlockEncoderOptions::RETURN_NEW_INSTRUCTION_OFFSETS;
        let encoded = BlockEncoder::encode(64, block, options).map_err(|error| format!("its first instructions cannot be moved: {error}"))?;

        // jmp [rip+0], and the address right behind it
        let mut code = vec![0xFF, 0x25, 0, 0, 0, 0];
        code.extend(ours.to_le_bytes());
        code.resize(MOVED, 0xCC);
        code.extend(&encoded.code_buffer);
        assert!(code.len() <= 0x1000);
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), near as *mut u8, code.len());
            let mut before = 0;
            if VirtualProtect(near as *const c_void, code.len(), PAGE_EXECUTE_READ, &mut before) == 0 {
                return Err("Windows does not allow new code here".into());
            }
            FlushInstructionCache(GetCurrentProcess(), near as *const c_void, code.len());
        }
        let moved = instructions.iter().zip(&encoded.new_instruction_offsets).filter(|(_, &offset)| offset != u32::MAX);
        let moved = moved.map(|(instruction, &offset)| (instruction.ip() as usize - target, near + MOVED + offset as usize)).collect();
        Ok(Self { target, near, moved, length, original: near + MOVED })
    }

    /// Where to go on for a thread that is between the instructions that have moved.
    fn moved_to(&self, address: usize) -> Option<usize> {
        let offset = address.checked_sub(self.target).filter(|offset| (1..self.length).contains(offset))?;
        self.moved.iter().find(|(was, _)| *was == offset).map(|(_, is)| *is)
    }

    /// The function's start has to be open for changes.
    unsafe fn write_jump(&self) {
        let mut jump = [0xE9; JUMP];
        jump[1..].copy_from_slice(&(self.near.wrapping_sub(self.target + JUMP) as i32).to_le_bytes());
        std::ptr::copy_nonoverlapping(jump.as_ptr(), self.target as *mut u8, JUMP);
    }
}

/// The instructions whose place the jump takes, and their length.
fn first_instructions(target: usize) -> Result<(Vec<Instruction>, usize), String> {
    const LONGEST: usize = 15;
    let mut bytes = [0; JUMP + LONGEST];
    // the function may end right before memory that is not there
    let there = (JUMP..=bytes.len()).rev().find(|&length| memory::read(target, &mut bytes[..length]));
    let mut decoder = Decoder::with_ip(64, &bytes[..there.ok_or("there is no code")?], target as u64, DecoderOptions::NONE);
    let (mut instructions, mut length) = (Vec::new(), 0);
    while length < JUMP {
        let instruction = decoder.decode();
        if instruction.is_invalid() {
            return Err(format!("its instructions are not known: {bytes:02X?}"));
        }
        length += instruction.len();
        if length < JUMP && ends(&instruction) {
            return Err(format!("it is too short: {bytes:02X?}"));
        }
        instructions.push(instruction);
    }
    let into = |instruction: &Instruction| (target + 1..target + length).contains(&(instruction.near_branch_target() as usize));
    if instructions.iter().any(into) {
        return Err(format!("it jumps back to its start: {bytes:02X?}"));
    }
    Ok((instructions, length))
}

/// Whether nothing that comes after the instruction is run.
fn ends(instruction: &Instruction) -> bool {
    matches!(instruction.flow_control(), FlowControl::UnconditionalBranch | FlowControl::IndirectBranch | FlowControl::Return | FlowControl::Interrupt | FlowControl::Exception)
}

/// A program often begins with a few instructions and a jump to its real start. Others compare those first instructions to
/// know the game, so the real start is the better place for a detour. If there is none, this is the entry itself.
pub fn past_entry(entry: usize) -> usize {
    const FEW: usize = 6;
    let mut bytes = [0; 15 * FEW];
    if !memory::read(entry, &mut bytes) {
        return entry;
    }
    let mut decoder = Decoder::with_ip(64, &bytes, entry as u64, DecoderOptions::NONE);
    for instruction in (0..FEW).map(|_| decoder.decode()) {
        match instruction.flow_control() {
            FlowControl::UnconditionalBranch if instruction.near_branch_target() != 0 => return instruction.near_branch_target() as usize,
            FlowControl::Next | FlowControl::Call if !instruction.is_invalid() => {}
            _ => break,
        }
    }
    entry
}

/// New memory that a short jump from `target` reaches, and that reaches the same places as the code there.
fn room_near(target: usize) -> Option<usize> {
    const REACH: usize = (1 << 31) - (1 << 24);
    let around = |address: usize| {
        let mut area: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let known = unsafe { VirtualQuery(address as *const c_void, &mut area, size_of_val(&area)) } != 0;
        known.then_some(area)
    };
    let take = |address: usize| {
        let memory = unsafe { VirtualAlloc(address as *const c_void, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        (memory != 0).then_some(memory)
    };
    // Downwards from the function. Windows says where an area that is in use begins, but not where a free one does.
    let mut address = target;
    while let Some(area) = around(address).filter(|_| target - address < REACH) {
        let start = if area.State == MEM_FREE { address & !(ROOM - 1) } else { area.AllocationBase as usize };
        if area.State == MEM_FREE && start != 0 {
            if let Some(memory) = take(start) {
                return Some(memory);
            }
        }
        let Some(below) = start.checked_sub(1) else { break };
        address = below;
    }
    // then upwards
    address = target;
    while let Some(area) = around(address).filter(|_| address - target < REACH) {
        let (place, end) = (address.next_multiple_of(ROOM), area.BaseAddress as usize + area.RegionSize);
        if area.State == MEM_FREE && place < end {
            if let Some(memory) = take(place) {
                return Some(memory);
            }
        }
        address = end;
    }
    None
}

/// Puts the detours in place, all at once. `others_run`: other threads may be calling these functions right now, so they
/// stand still meanwhile. False if Windows does not let the code be changed. Then nothing is.
pub fn put(detours: &[Detour], others_run: bool) -> bool {
    fn open_all(detours: &[Detour], write: &mut dyn FnMut()) -> bool {
        match detours {
            [] => {
                write();
                true
            }
            [first, rest @ ..] => memory::with_code_open(first.target, JUMP, || open_all(rest, write)).unwrap_or(false),
        }
    }
    let threads = if others_run { other_threads() } else { Vec::new() };
    let done = open_all(detours, &mut || unsafe {
        // Nothing in here may ask for memory: a thread that stands still could be in the middle of doing so.
        for &thread in &threads {
            SuspendThread(thread);
        }
        detours.iter().for_each(|detour| detour.write_jump());
        for &thread in &threads {
            move_along(thread, detours);
            ResumeThread(thread);
        }
    });
    for thread in threads {
        unsafe { CloseHandle(thread) };
    }
    done
}

/// Windows wants this at an even place.
#[repr(C, align(16))]
struct Context(CONTEXT);

unsafe fn move_along(thread: HANDLE, detours: &[Detour]) {
    let mut context: Context = std::mem::zeroed();
    context.0.ContextFlags = CONTEXT_CONTROL_AMD64;
    if GetThreadContext(thread, &mut context.0) == 0 {
        return;
    }
    if let Some(address) = detours.iter().find_map(|detour| detour.moved_to(context.0.Rip as usize)) {
        context.0.Rip = address as u64;
        SetThreadContext(thread, &context.0);
    }
}

fn other_threads() -> Vec<HANDLE> {
    let mut threads = Vec::new();
    unsafe {
        let (process, own) = (GetCurrentProcessId(), GetCurrentThreadId());
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if list == INVALID_HANDLE_VALUE {
            return threads;
        }
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of_val(&entry) as u32;
        let mut more = Thread32First(list, &mut entry);
        while more != 0 {
            if entry.th32OwnerProcessID == process && entry.th32ThreadID != own {
                let thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_SET_CONTEXT, 0, entry.th32ThreadID);
                threads.extend((!thread.is_null()).then_some(thread));
            }
            more = Thread32Next(list, &mut entry);
        }
        CloseHandle(list);
    }
    threads
}

#[cfg(test)]
mod tests {
    use nyxara_mods::detour::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    type Number = extern "system" fn(u64) -> u64;

    /// A function with this code, in memory of its own. `data`: 8 bytes at 0x800 that it can read.
    fn function(code: &[u8], data: u64) -> usize {
        unsafe {
            let memory = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as *mut u8;
            std::ptr::write_bytes(memory, 0xCC, 0x1000);
            std::ptr::copy_nonoverlapping(code.as_ptr(), memory, code.len());
            (memory.add(0x800) as *mut u64).write(data);
            let mut before = 0;
            assert_ne!(VirtualProtect(memory.cast(), 0x1000, PAGE_EXECUTE_READ, &mut before), 0);
            memory as usize
        }
    }

    fn call(address: usize, number: u64) -> u64 {
        unsafe { std::mem::transmute::<usize, Number>(address)(number) }
    }

    extern "system" fn hundred(number: u64) -> u64 {
        100 + number
    }

    fn swap(code: &[u8], numbers: [(u64, u64); 2]) {
        let target = function(code, 40);
        numbers.iter().for_each(|&(number, answer)| assert_eq!(call(target, number), answer, "{code:02X?}"));
        let detour = Detour::new(target, hundred as *const () as usize).unwrap();
        numbers.iter().for_each(|&(number, answer)| assert_eq!((call(target, number), call(detour.original, number)), (answer, answer), "{code:02X?}"));
        let original = detour.original;
        assert!(put(&[detour], true));
        numbers.iter().for_each(|&(number, answer)| assert_eq!((call(target, number), call(original, number)), (100 + number, answer), "{code:02X?}"));
    }

    #[test]
    fn the_function_can_still_be_called() {
        // lea rax,[rcx+1]; add rax,1; ret
        swap(&[0x48, 0x8D, 0x41, 1, 0x48, 0x83, 0xC0, 1, 0xC3], [(1, 3), (5, 7)]);
        // mov rax,[rip+0x7F9]; add rax,rcx; ret: it reads something next to it
        swap(&[0x48, 0x8B, 5, 0xF9, 7, 0, 0, 0x48, 1, 0xC8, 0xC3], [(1, 41), (2, 42)]);
        // jmp to the rest, as another detour would leave it
        swap(&[0xE9, 3, 0, 0, 0, 0xCC, 0xCC, 0xCC, 0x48, 0x8D, 0x41, 9, 0xC3], [(1, 10), (2, 11)]);
        // test rcx,rcx; jz; mov rax,rcx; ret; xor eax,eax; dec rax; ret: a short jump over what stays
        swap(&[0x48, 0x85, 0xC9, 0x74, 4, 0x48, 0x89, 0xC8, 0xC3, 0x31, 0xC0, 0x48, 0xFF, 0xC8, 0xC3], [(7, 7), (0, u64::MAX)]);
        // call the next function; add rax,rcx; ret; that one: mov eax,3; ret
        swap(&[0xE8, 4, 0, 0, 0, 0x48, 1, 0xC8, 0xC3, 0xB8, 3, 0, 0, 0, 0xC3], [(1, 4), (2, 5)]);
    }

    #[test]
    fn what_cannot_be_moved_is_left_alone() {
        let problem = |code: &[u8]| {
            let target = function(code, 0);
            let problem = Detour::new(target, 1).err().unwrap();
            let mut now = vec![0; code.len()];
            assert!(memory::read(target, &mut now) && now == code);
            problem
        };
        assert!(problem(&[0x31, 0xC0, 0xC3]).contains("too short"));
        assert!(problem(&[0x06, 0x06, 0x06, 0x06, 0x06]).contains("not known"));
        // dec rcx; jnz to itself + 1; ret
        assert!(problem(&[0x48, 0xFF, 0xC9, 0x75, 0xFC, 0xC3]).contains("jumps back"));
        assert!(Detour::new(16, 1).err().unwrap().contains("no code"));
    }

    #[test]
    fn functions_of_windows() {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
        let library = unsafe { GetModuleHandleA(c"kernelbase.dll".as_ptr().cast()) };
        for name in [c"CreateFileW", c"CreateFile2", c"ReadFile", c"CloseHandle"] {
            let target = unsafe { GetProcAddress(library, name.as_ptr().cast()) }.unwrap() as usize;
            let detour = Detour::new(target, 1).unwrap();
            assert!(detour.near.abs_diff(target) < 1 << 31, "{name:?}");
        }
    }

    /// The game is larger than 100 MB, and all of that is in use around its functions.
    #[test]
    fn finds_room_beside_something_large() {
        const LARGE: usize = 512 << 20;
        let begin = std::time::Instant::now();
        let large = unsafe { VirtualAlloc(std::ptr::null(), LARGE, MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(large, 0);
        for target in [large, large + LARGE / 2 + 5, large + LARGE - 1] {
            let near = room_near(target).unwrap();
            assert!(near.abs_diff(target) < 1 << 31 && !(large..large + LARGE).contains(&near), "{near:#X} for {target:#X}");
        }
        assert!(begin.elapsed().as_millis() < 500, "it takes too long: {:?}", begin.elapsed());
    }

    #[test]
    fn the_real_start_of_a_program() {
        // sub rsp,28h; call; add rsp,28h; jmp +0x10
        let usual = [0x48, 0x83, 0xEC, 0x28, 0xE8, 0x20, 0, 0, 0, 0x48, 0x83, 0xC4, 0x28, 0xE9, 0x10, 0, 0, 0];
        let entry = function(&usual, 0);
        assert_eq!(past_entry(entry), entry + 18 + 0x10);
        for other in [&[0x48, 0x83, 0xEC, 0x28, 0xC3][..], &[0x48, 0x85, 0xC9, 0x74, 4, 0xE9, 1, 0, 0, 0], &[0x90; 8], &[0xFF, 0x25, 0, 0, 0, 0]] {
            let entry = function(other, 0);
            assert_eq!(past_entry(entry), entry, "{other:02X?}");
        }
        assert_eq!(past_entry(16), 16);
    }

    /// Threads call the function without a pause while it is replaced. Each answer has to be the old or the new one.
    #[test]
    fn while_others_call_it() {
        static STOP: AtomicBool = AtomicBool::new(false);
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        // many short instructions, so that threads are often between them: nop, nop, nop, inc rcx; mov rax,rcx; ret
        let code = [0x90, 0x90, 0x90, 0x48, 0xFF, 0xC1, 0x48, 0x89, 0xC8, 0xC3];
        for _ in 0..15 {
            STOP.store(false, Ordering::SeqCst);
            CALLS.store(0, Ordering::SeqCst);
            let target = function(&code, 0);
            let detour = Detour::new(target, hundred as *const () as usize).unwrap();
            std::thread::scope(|scope| {
                for number in 0..3 {
                    scope.spawn(move || {
                        while !STOP.load(Ordering::Relaxed) {
                            let answer = call(target, number);
                            assert!(answer == number + 1 || answer == 100 + number, "{answer}");
                            CALLS.fetch_add(1, Ordering::Relaxed);
                        }
                    });
                }
                let wait = |calls: usize| while CALLS.load(Ordering::Relaxed) < calls { std::hint::spin_loop() };
                wait(1000);
                assert!(put(&[detour], true));
                assert_eq!(call(target, 1), 101);
                wait(CALLS.load(Ordering::Relaxed) + 1000);
                STOP.store(true, Ordering::SeqCst);
            });
        }
    }

    #[test]
    fn a_thread_goes_on_where_its_instruction_is_now() {
        let target = function(&[0x90, 0x90, 0x48, 0x8D, 0x41, 1, 0xC3], 0);
        let detour = Detour::new(target, 1).unwrap();
        let start = detour.original;
        assert_eq!([0, 1, 2, 3, 6].map(|offset| detour.moved_to(target + offset)), [None, Some(start + 1), Some(start + 2), None, None]);
        assert_eq!(detour.moved_to(target - 1), None);
    }
}
