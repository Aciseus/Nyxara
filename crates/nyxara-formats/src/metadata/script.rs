//! The game's scripts (type 89, `.zscript`): programs for a machine that the game brings with it.
//!
//! The file is a resource with one block. Its header has: +0x10 the script's hash, +0x1C eight bytes that mark a script,
//! +0xE8 and +0xF8 where the instructions are and their bytes, +0xF0 where its data is, +0x111 a byte whose lowest bit
//! says that the instructions are hidden, +0x144 and +0x148 the number and place of the scripts it uses (24 bytes each,
//! with the hash at +8; the first is itself).
//!
//! An instruction is a u16, its number, and as many bytes as that number always has (`LENGTHS`). The machine
//! works on a stack: most instructions take values from it and put their result on it. In a hidden program the numbers
//! and the other bytes are multiplied, and the bytes first mixed with a key by their place in the instruction.
//!
//! The game itself is called through "natives", functions that the scripts know by their address in the game's program.
//! Their names are not in the game: a table that others have made can be named in NYXARA_NATIVES.

use nyxara_core::error::{ensure, Context, Result};
use nyxara_core::resource::{Resource, Value};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

const MARK: u64 = 0x5936_CAB2_EADB_CE67;
const NUMBER_FACTOR: u16 = 0x3315;
const BYTE_FACTOR: u8 = 0x6D;
const BYTE_KEY: [u8; 16] = [0x85, 0x94, 0xA7, 0xB6, 0xC1, 0xD0, 0xE3, 0xF2, 0x0D, 0x1C, 0x2F, 0x3E, 0x49, 0x58, 0x6B, 0x7A];

/// The bytes of each instruction by its number, as a digit in base 36. 0 is one that no script of the game has, so
/// that its length is not known.
const LENGTHS: &str = "\
    232222244343322222224433222222243222222222222366A6I36233333333334333333344444445333333334344444454333333444303\
    334333334444444577233347506548674322332367262263A6366366666666666666666666666666666666622222222222222222222222\
    222222222222224AI222222422222322222222233333023333332222222222222222222222222222222222222222222222222222222222\
    22222222222202220202222222222222222224443624763446222222222222346446600404444446400006080400446407007797444446\
    4444467777907707797926666002323332222222222222222E3333333333377470270884400260776266222667";

/// What Nyxara calls the instructions, from the numbers on that are given. The names in braces share their beginning.
/// `s8` to `u64` are whole numbers with and without sign by their bits, `f32` and `f64` broken ones, `n` a value of any
/// size, `ref` one that the game keeps count of. Those left out have no name yet.
const NAMES: &[(usize, &str)] = &[
    (0, "nothing arg arg.{0,1,2,3,4} args args_4 set_arg set_args arg_place"),
    (12, "local local.{0,1,2,3,4,5,6} locals locals_4 local_place set_local set_local.{0,1,2,3,4,5,6} set_locals keep_local"),
    (33, "put put put put put put put put put put put put put.{8,s32,f32,s64,4x4,4x16} put text copy copy_n copy_from"),
    (56, "member.{s8,u8,s16,u16,s32} own.s32 member.s64 own.s64 member.n member_place"),
    (66, "value_member.{s8,u8,s16,u16,s32,s64,n} static_member.{s8,u8,s16,u16,s32,s64,n}"),
    (80, "at.{s8,u8,s16,u16,s32} own_at.s32 at.s64 own_at.s64 at.n move_place static.{s8,u8,s16,u16,s32,s64,n} static_place"),
    (99, "set_member.{8,16,32,64,ref,n,4n,nref} set_value_member.{8,16,32,64,ref,n} set_at.{8,16,32,64,ref,n,4n,n8} set_static.{8,16,32,64,n}"),
    (126, "function method_function drop drop_n drop_below begin begin.args call call.near call_method.{a,b,c} call_game native call_value"),
    (141, "cast cast_game count_ref return return.1 return.n convert_game set_item.ref box_game box make_value make_task make item.ref item_place"),
    (156, "go go.near choose if_not if_not.near if_not.64 if if.near if.64"),
    (165, "if_equal.{32,64,f32,f64} if_not_equal.{32,64,f32,f64} if_more.{s32,u32,s64,u64,f32,f64} if_not_less.{s32,u32,s64,u64,f32,f64}"),
    (185, "if_less.{s32,u32,s64,u64,f32,f64} if_not_more.{s32,u32,s64,u64,f32,f64} not.{32,64} is.{32,64}"),
    (201, "equal.{32,64,f32,f64} more.{s32,u32,s64,u64,f32,f64} less.s32"),
    (233, "select select.{8,32,64} read.{s8,u8,s16,u16,s32,s64,n} write.{8,16,32,64,ref} follow_twice"),
    (250, "add.{32,64,f32,f64} subtract.{32,64,f32,f64} up up_arg up_local up_member up_at arg_then_up local_then_up"),
    (265, "down down_arg down_local down_member down_at arg_then_down local_then_down multiply.{32,64,f32,f64}"),
    (276, "divide.{s32,u32,s64,u64,f32,f64} rest.{s32,u32,s64,u64,f32,f64} and.{32,64} or.{32,64} xor.{32,64} invert.{32,64}"),
    (296, "shift_up.{32,64} shift_down.{s32,u32,s64,u64} negate.{32,64,f32,f64} size.{32,64,f32} root.f32"),
    (321, "larger.{s32,u32,s64,u64,f32} smaller.{s32,u32,s64,u64,f32}"),
    (341, "to_s8 to_s8 to_u8 to_u8 to_s16 to_s16 to_u16 to_u16 nothing f32_to_s32 f64_to_s32 to_same s32_to_s64 f32_to_s64 f64_to_s64 u32_to_u64"),
    (357, "s32_to_f32 u32_to_f32 s64_to_f32 u64_to_f32 f64_to_f32 s32_to_f64 u32_to_f64 s64_to_f64 u64_to_f64 f32_to_f64"),
    (367, "call_game.b reserve call_game.c unbox_game unbox move_place.8 box_game.b"),
    (377, "clear compare to_type text.n length item.{s8,u8,s16,u16,s32,n} set_item.{8,16,32,ref_b,n}"),
    (393, "far_local far_locals far_local_place set_far_local set_far_locals begin.far"),
    (400, "method_function.b"),
    (403, "far_member.{s8,u8,s16,u16,s32,s64,n} far_member_place"),
    (418, "far_at.{s8,u8,s16,u16,s32,s64}"),
    (425, "move_place.far far_static.{s8,u8,s16,u16,s32,s64,n} far_static_place set_far_member.{8,16,32,64,ref}"),
    (440, "set_far_at.{8,16,32,64,ref}"),
    (446, "set_far_static.{8,16,32,64,n} global.{s8,u8,s16,u16,s32,s64,n} global_place"),
    (460, "length.64"),
    (505, "go_to_function clear_result"),
];

static NAMED: LazyLock<HashMap<usize, String>> = LazyLock::new(|| {
    let named = |&(first, names): &(usize, &'static str)| {
        let all = names.split(' ').flat_map(|name| match name.split_once('{') {
            None => vec![name.to_string()],
            Some((start, ends)) => ends.trim_end_matches('}').split(',').map(|end| format!("{start}{end}")).collect(),
        });
        all.enumerate().map(move |(at, name)| (first + at, name)).collect::<Vec<_>>()
    };
    NAMES.iter().flat_map(named).collect()
});

// the instructions that need care
const PUT_S32: usize = 46;
const PUT_F32: usize = 47;
const PUT_S64: usize = 48;
const TEXT: usize = 52;
const CALLS: [usize; 2] = [126, 133];
const NEAR_CALL: usize = 134;
const NATIVE: usize = 139;
const CHOOSE: usize = 158;
const FAR_JUMPS: RangeInclusive<usize> = 156..=196;
const NEAR_JUMPS: [usize; 3] = [157, 160, 163];

struct Instruction {
    /// Where it starts, from the first one.
    at: usize,
    number: usize,
    /// what follows the number, readable
    rest: Vec<u8>,
}

impl Instruction {
    fn get<T: Value>(&self, at: usize) -> T {
        T::read(&self.rest[at..])
    }

    fn name(&self) -> String {
        NAMED.get(&self.number).cloned().unwrap_or_else(|| format!("instruction_{}", self.number))
    }

    fn rest_in_hex(&self) -> String {
        self.rest.iter().map(|byte| format!(" {byte:02x}")).collect()
    }

    /// The place `distance` away. Distances count from behind the number.
    fn away(&self, distance: i32) -> usize {
        (self.at + 2).wrapping_add_signed(distance as isize)
    }

    /// Where the program goes on, if this can make it go elsewhere.
    fn jump(&self) -> Option<usize> {
        match self.number {
            number if NEAR_JUMPS.contains(&number) => Some(self.away(self.get::<i8>(0).into())),
            CHOOSE => None,
            number if FAR_JUMPS.contains(&number) => Some(self.away(self.get(0))),
            _ => None,
        }
    }
}

pub struct Script<'a> {
    file: Resource<'a>,
    hash: u32,
    data: usize,
    length: usize,
    uses: Vec<u32>,
    instructions: Vec<Instruction>,
}

/// Whether this is a script.
pub fn is_program(bytes: &[u8]) -> bool {
    nyxara_core::resource::value(bytes, 0x1C) == Some(MARK)
}

impl<'a> Script<'a> {
    pub fn read(bytes: &'a [u8]) -> Result<Script<'a>> {
        ensure!(is_program(bytes), "this is not a script");
        let file = Resource::new(bytes, bytes.len());
        let length = file.get::<u32>(0xF8)? as usize;
        let program = file.part(file.target(0xE8)?, length).context("a script that ends too early")?;
        let hidden = file.get::<u8>(0x111)? & 1 == 1;
        let mut instructions = Vec::new();
        let mut at = 0;
        while at < length {
            let instruction = instruction(program, at, hidden).with_context(|| format!("the instruction at 0x{at:x}"))?;
            at += 2 + instruction.rest.len();
            instructions.push(instruction);
        }
        let uses = match file.get::<u32>(0x144)? as usize {
            0 => Vec::new(),
            count => file.list::<[u32; 6]>(file.target(0x148)?, count)?.iter().map(|used| used[2]).collect(),
        };
        Ok(Script { file, hash: file.get(0x10)?, data: file.target(0xF0)?, length, uses, instructions })
    }

    /// The places that `CHOOSE` goes to for the values from 0 on.
    fn choices(&self, instruction: &Instruction) -> Result<Vec<usize>> {
        let [count, table] = instruction.get::<[u32; 2]>(0);
        let distances = self.file.list::<i32>(self.data + table as usize, count as usize).context("a choice without its places")?;
        Ok(distances.into_iter().map(|distance| instruction.away(distance)).collect())
    }

    /// Every place that is jumped to.
    fn marks(&self) -> Result<BTreeSet<usize>> {
        let mut marks: BTreeSet<usize> = self.instructions.iter().filter_map(Instruction::jump).collect();
        for choice in self.instructions.iter().filter(|instruction| instruction.number == CHOOSE) {
            marks.extend(self.choices(choice)?);
        }
        Ok(marks)
    }

    /// The function that a call goes to, with its script unless that is this one.
    fn called(&self, instruction: &Instruction) -> String {
        let script = usize::from(instruction.rest[0]);
        let place = if instruction.number == NEAR_CALL { instruction.get::<u16>(1).into() } else { instruction.get::<u32>(1) };
        let script = match (script, self.uses.get(script)) {
            (0, _) => String::new(),
            (_, Some(hash)) => format!("{hash:08x}:"),
            (number, None) => format!("script_{number}:"),
        };
        format!("{script}f_{place:x}")
    }

    /// The natives it calls, by their address, and how often.
    pub fn calls(&self) -> BTreeMap<u32, usize> {
        let mut calls = BTreeMap::new();
        for native in self.instructions.iter().filter(|instruction| instruction.number == NATIVE) {
            *calls.entry(native.get(0)).or_default() += 1;
        }
        calls
    }

    /// Every instruction on a line.
    pub fn listing(&self, natives: &Natives) -> Result<String> {
        let uses: String = self.uses.iter().skip(1).map(|hash| format!(" {hash:08x}")).collect();
        let mut out = format!("; script {:08x}: {} instructions in {} bytes\n", self.hash, self.instructions.len(), self.length);
        if !uses.is_empty() {
            writeln!(out, "; uses{uses}")?;
        }
        let marks = self.marks()?;
        for instruction in &self.instructions {
            if marks.contains(&instruction.at) {
                writeln!(out, "L_{:x}:", instruction.at)?;
            }
            let more = match instruction.number {
                PUT_S32 => format!(" {}", instruction.get::<i32>(0)),
                PUT_F32 => format!(" {}", instruction.get::<f32>(0)),
                PUT_S64 => format!(" 0x{:x}", instruction.get::<u64>(0)),
                TEXT => format!(" data+0x{:x}", instruction.get::<u32>(0)),
                NEAR_CALL => format!(" {}", self.called(instruction)),
                number if CALLS.contains(&number) => format!(" {}", self.called(instruction)),
                NATIVE => format!(" {} {} {}", natives.name(instruction.get(0)), instruction.rest[4], instruction.rest[5]),
                CHOOSE => self.choices(instruction)?.iter().map(|place| format!(" L_{place:x}")).collect(),
                _ => instruction.jump().map_or_else(|| instruction.rest_in_hex(), |place| format!(" L_{place:x}")),
            };
            writeln!(out, "  {:7x}  {}{more}", instruction.at, instruction.name())?;
        }
        Ok(out)
    }

    /// The script as something like a program in a common language, to read. Values that would go over the stack are
    /// put where they are used. What is not understood stays an instruction, with what is on the stack put before it.
    pub fn program(&self, natives: &Natives) -> Result<String> {
        let mut text = Program { out: format!("// script {:08x}, made readable from {} instructions\n", self.hash, self.instructions.len()), ..Program::default() };
        let marks = self.marks()?;
        for instruction in &self.instructions {
            if marks.contains(&instruction.at) {
                text.settle();
                writeln!(text.out, "  L_{:x}:", instruction.at)?;
            }
            text.add(self, instruction, natives)?;
        }
        text.settle();
        text.end_function();
        Ok(text.out)
    }
}

fn instruction(program: &[u8], at: usize, hidden: bool) -> Result<Instruction> {
    let file = Resource::new(program, program.len());
    let stored = file.get::<u16>(at)?;
    let number = usize::from(if hidden { stored.wrapping_mul(NUMBER_FACTOR) } else { stored });
    let digit = LENGTHS.as_bytes().get(number).with_context(|| format!("has the number {number}, which the game does not know"))?;
    let length = char::from(*digit).to_digit(36).unwrap_or(0) as usize;
    ensure!(length > 0, "has the number {number}, whose length is not known");
    let mut rest = file.part(at + 2, length - 2)?.to_vec();
    if hidden {
        rest.iter_mut().zip(BYTE_KEY).for_each(|(byte, key)| *byte = (*byte ^ key).wrapping_mul(BYTE_FACTOR));
    }
    Ok(Instruction { at, number, rest })
}

/// How an instruction makes one value from those on the stack, if it is of that kind.
enum Makes {
    /// from two, with this between them
    Between(&'static str),
    /// from two, as a function
    OfTwo(&'static str),
    /// from one, with this around it
    Around(String, &'static str),
}

impl Makes {
    fn by(number: usize) -> Option<Makes> {
        let around = |before: &str, after| Some(Makes::Around(before.to_string(), after));
        Some(match number {
            201..=204 => Makes::Between("=="),
            205..=210 => Makes::Between(">"),
            211 => Makes::Between("<"),
            250..=253 => Makes::Between("+"),
            254..=257 => Makes::Between("-"),
            272..=275 => Makes::Between("*"),
            276..=281 => Makes::Between("/"),
            282..=287 => Makes::Between("%"),
            288 | 289 => Makes::Between("&"),
            290 | 291 => Makes::Between("|"),
            292 | 293 => Makes::Between("^"),
            296 | 297 => Makes::Between("<<"),
            298..=301 => Makes::Between(">>"),
            321..=325 => Makes::OfTwo("max"),
            326..=330 => Makes::OfTwo("min"),
            197 | 198 => return around("!", ""),
            199 | 200 => return around("bool(", ")"),
            294 | 295 => return around("~", ""),
            302..=305 => return around("-", ""),
            306..=308 => return around("abs(", ")"),
            309 => return around("sqrt(", ")"),
            341..=348 | 350..=366 => {
                let name = &NAMED[&number];
                Makes::Around(format!("({})", name.rsplit("to_").next().unwrap_or(name)), "")
            }
            _ => return None,
        })
    }
}

/// How two values are compared by an instruction that then jumps or not.
fn comparison(number: usize) -> Option<&'static str> {
    Some(match number {
        165..=168 => "==",
        169..=172 => "!=",
        173..=178 => ">",
        179..=184 => ">=",
        185..=190 => "<",
        191..=196 => "<=",
        _ => return None,
    })
}

#[derive(Default)]
struct Program {
    out: String,
    /// The values on the stack, as they would be written.
    stack: Vec<String>,
    in_function: bool,
}

impl Program {
    fn take(&mut self) -> String {
        self.stack.pop().unwrap_or_else(|| "?".to_string())
    }

    /// The highest two values, the lower one first.
    fn take_two(&mut self) -> [String; 2] {
        let second = self.take();
        [self.take(), second]
    }

    fn put(&mut self, value: impl std::fmt::Display) {
        self.stack.push(value.to_string());
    }

    fn line(&mut self, line: std::fmt::Arguments) {
        let _ = writeln!(self.out, "    {line};");
    }

    /// Writes what is on the stack, for something that is not understood may use it.
    fn settle(&mut self) {
        for value in std::mem::take(&mut self.stack) {
            self.line(format_args!("push {value}"));
        }
    }

    fn end_function(&mut self) {
        if std::mem::replace(&mut self.in_function, false) {
            self.out.push_str("}\n\n");
        }
    }

    fn add(&mut self, script: &Script, instruction: &Instruction, natives: &Natives) -> Result<()> {
        let rest = &instruction.rest;
        let first = rest.first().copied().unwrap_or(0);
        let variable = |number: usize| match number { ..=11 => "arg", _ => "local" };
        match instruction.number {
            0 | 349 => {}
            131 | 132 | 398 => {
                self.settle();
                self.end_function();
                writeln!(self.out, "func f_{:x}() {{", instruction.at)?;
                self.in_function = true;
            }
            144..=146 => {
                let value = if instruction.number == 145 { format!(" {}", self.take()) } else { String::new() };
                self.settle();
                self.line(format_args!("return{value}"));
            }
            number @ (1 | 12) => self.put(format_args!("{}_{first}", variable(number))),
            number @ 2..=6 => self.put(format_args!("arg_{}", number - 2)),
            number @ 13..=19 => self.put(format_args!("local_{}", number - 13)),
            number @ (7 | 8 | 20 | 21) => (0..rest[1]).for_each(|part| self.put(format_args!("{}_{first}[{part}]", variable(number)))),
            number @ (9 | 23) => {
                let value = self.take();
                self.line(format_args!("{}_{first} = {value}", variable(number)));
            }
            number @ 24..=30 => {
                let value = self.take();
                self.line(format_args!("local_{} = {value}", number - 24));
            }
            PUT_S32 => self.put(instruction.get::<i32>(0)),
            PUT_F32 => self.put(format_args!("{:?}f", instruction.get::<f32>(0))),
            PUT_S64 => self.put(format_args!("0x{:x}", instruction.get::<u64>(0))),
            TEXT => self.put(format_args!("text(data+0x{:x})", instruction.get::<u32>(0))),
            53 => {
                let value = self.take();
                self.stack.extend([value.clone(), value]);
            }
            128 => {
                let value = self.take();
                self.line(format_args!("{value}"));
            }
            NATIVE => {
                let mut arguments: Vec<String> = (0..rest[4].min(64)).map(|_| self.take()).collect();
                arguments.reverse();
                let call = format!("{}({})", natives.name(instruction.get(0)), arguments.join(", "));
                match rest[5] {
                    1 => self.put(call),
                    results => {
                        self.settle();
                        let result = if results == 0 { "" } else { "results = " };
                        self.line(format_args!("{result}{call}"));
                        (0..results).for_each(|result| self.put(format_args!("results[{result}]")));
                    }
                }
            }
            number if CALLS.contains(&number) || number == NEAR_CALL => {
                // how many of the values on the stack it takes is not known
                self.settle();
                self.line(format_args!("result = {}(stack)", script.called(instruction)));
            }
            CHOOSE => {
                let value = self.take();
                self.settle();
                let cases: String = script.choices(instruction)?.iter().enumerate().map(|(value, place)| format!(" case {value}: goto L_{place:x};")).collect();
                writeln!(self.out, "    switch ({value}) {{{cases} }}")?;
            }
            number => {
                if let Some(place) = instruction.jump() {
                    let condition = match (number, comparison(number)) {
                        (156 | 157, _) => String::new(),
                        (_, Some(sign)) => {
                            let [one, other] = self.take_two();
                            format!("if ({one} {sign} {other}) ")
                        }
                        (159..=161, _) => format!("if (!{}) ", self.take()),
                        _ => format!("if ({}) ", self.take()),
                    };
                    self.settle();
                    self.line(format_args!("{condition}goto L_{place:x}"));
                    return Ok(());
                }
                match Makes::by(number) {
                    Some(Makes::Between(sign)) => {
                        let [one, other] = self.take_two();
                        self.put(format_args!("({one} {sign} {other})"));
                    }
                    Some(Makes::OfTwo(function)) => {
                        let [one, other] = self.take_two();
                        self.put(format_args!("{function}({one}, {other})"));
                    }
                    Some(Makes::Around(before, after)) => {
                        let value = self.take();
                        self.put(format_args!("{before}{value}{after}"));
                    }
                    None => {
                        self.settle();
                        self.line(format_args!("{}{}", instruction.name(), instruction.rest_in_hex()));
                    }
                }
            }
        }
        Ok(())
    }
}

/// Names of natives by their address.
#[derive(Clone, Default)]
pub struct Natives(pub HashMap<u32, String>);

impl Natives {
    /// Reads a table as JSON: `natives` is a list of `{ name, rva }`, or has the names as keys of `{ rva, namespace }`.
    pub fn read(json: &[u8]) -> Result<Natives> {
        let table: Json = serde_json::from_slice(json).context("the table of natives is not JSON")?;
        let native = |name: &str, about: &Json| {
            let address = u32::from_str_radix(about["rva"].as_str()?.trim_start_matches("0x"), 16).ok()?;
            Some((address, about["namespace"].as_str().map_or_else(|| name.to_string(), |space| format!("{space}::{name}"))))
        };
        match &table["natives"] {
            Json::Array(list) => Ok(Natives(list.iter().filter_map(|about| native(about["name"].as_str()?, about)).collect())),
            Json::Object(list) => Ok(Natives(list.iter().filter_map(|(name, about)| native(name, about)).collect())),
            _ => nyxara_core::error::bail!("the table has no `natives`"),
        }
    }

    /// The table that NYXARA_NATIVES names.
    pub fn usual() -> &'static Natives {
        static USUAL: LazyLock<Natives> = LazyLock::new(|| std::env::var("NYXARA_NATIVES").map_or_else(|_| Natives::default(), |file| Natives::load(&file)));
        &USUAL
    }

    /// The table in a file, or an empty one if it does not read, which is said.
    pub fn load(file: &str) -> Natives {
        std::fs::read(file).map_err(Into::into).and_then(|json| Natives::read(&json)).unwrap_or_else(|error| {
            eprintln!("warning: natives have no names, for {file} does not read: {error:#}");
            Natives::default()
        })
    }

    fn name(&self, address: u32) -> String {
        self.0.get(&address).cloned().unwrap_or_else(|| format!("native_{address:x}"))
    }
}

#[cfg(test)]
mod tests {
    use nyxara_core::resource::making::Put;
    use nyxara_formats::metadata::script::*;

    /// A script with these instructions and this data, hidden or not.
    fn script(instructions: &[(usize, &[u8])], data: &[i32], hidden: bool) -> Vec<u8> {
        let mut program = Vec::new();
        for (number, rest) in instructions {
            assert_eq!(rest.len() as u32 + 2, char::from(LENGTHS.as_bytes()[*number]).to_digit(36).unwrap(), "instruction {number}");
            let mut stored = *number as u16;
            let mut rest = rest.to_vec();
            if hidden {
                stored = (0..=u16::MAX).find(|stored| stored.wrapping_mul(NUMBER_FACTOR) == *number as u16).unwrap();
                for (byte, key) in rest.iter_mut().zip(BYTE_KEY) {
                    *byte = (0..=255u8).find(|stored| (stored ^ key).wrapping_mul(BYTE_FACTOR) == *byte).unwrap();
                }
            }
            program.extend(stored.to_le_bytes());
            program.extend(rest);
        }
        let mut file = vec![0; 0x300];
        file.put(0x10, 0xABCD_1234u32.to_le_bytes());
        file.put(0x1C, MARK.to_le_bytes());
        file[0x111] = hidden.into();
        file.put_address(0xE8, 0x180);
        file.put_address(0xF0, 0x280);
        file.put(0xF8, (program.len() as u32).to_le_bytes());
        file.put(0x144, [2]);
        file.put_address(0x148, 0x150);
        file.put(0x170, 7u32.to_le_bytes());
        file.put(0x180, program);
        for (at, number) in data.iter().enumerate() {
            file.put(0x280 + 4 * at, number.to_le_bytes());
        }
        file
    }

    #[test]
    fn every_instruction_has_a_length_and_most_a_name() {
        assert_eq!(LENGTHS.len(), 530);
        assert_eq!(NAMED.len(), NAMES.iter().map(|(_, names)| names.split(' ').map(|name| name.split(',').count()).sum::<usize>()).sum::<usize>(), "two names for a number");
        // the lengths tell whether a name is at the right number
        let length = |name: &str| NAMED.iter().find(|(_, own)| *own == name).map(|(number, _)| LENGTHS.as_bytes()[*number]);
        for (name, digit) in [("put.s64", b'A'), ("put.4x16", b'I'), ("choose", b'A'), ("native", b'8'), ("select.64", b'I'), ("far_static_place", b'7'), ("set_far_static.n", b'9'), ("length.64", b'2'), ("clear_result", b'2'), ("box_game.b", b'4')] {
            assert_eq!(length(name), Some(digit), "{name}");
        }
    }

    #[test]
    fn a_hidden_script_is_listed() {
        let file = script(&[
            (PUT_S32, &7i32.to_le_bytes()),            // 0
            (162, &22i32.to_le_bytes()),               // 6
            (NATIVE, &[0x34, 0x12, 0, 0, 0, 1]),       // c
            (CHOOSE, &[2, 0, 0, 0, 0, 0, 0, 0]),       // 14
            (133, &[1, 0x20, 0, 0, 0]),                // 1e
            (144, &[]),                                // 25
        ], &[8, -10], true);
        let natives = Natives::read(br#"{"natives": {"N": {"rva": "0x1234", "namespace": "NS"}}}"#).unwrap();
        let script = Script::read(&file).unwrap();
        let listing = script.listing(&natives).unwrap();
        let right = "; script abcd1234: 6 instructions in 39 bytes\n; uses 00000007\n        0  put.s32 7\n        6  if L_1e\nL_c:\n        c  native NS::N 0 1\n       14  choose L_1e L_c\nL_1e:\n       1e  call 00000007:f_20\n       25  return\n";
        assert_eq!(listing, right);
        assert_eq!(script.calls(), BTreeMap::from([(0x1234, 1)]));
        assert!(script.listing(&Natives::default()).unwrap().contains("native native_1234 0 1"));
        let mut broken = file.clone();
        broken.put(0xF8, 38u32.to_le_bytes());
        assert!(Script::read(&broken).is_err());
        broken.put(0x1C, [0]);
        assert!(!is_program(&broken) && Script::read(&broken).is_err());
    }

    #[test]
    fn a_script_becomes_readable() {
        let file = script(&[
            (131, &[1]),
            (PUT_S32, &7i32.to_le_bytes()), (23, &[2]),
            (14, &[]), (PUT_S32, &3i32.to_le_bytes()), (250, &[]), (PUT_F32, &1.5f32.to_le_bytes()), (NATIVE, &[0x34, 0x12, 0, 0, 2, 0]),
            (2, &[]), (197, &[]), (3, &[]), (357, &[]), (165, &2i32.to_le_bytes()),
            (2, &[]), (89, &[4]),
            (131, &[0]), (3, &[]), (145, &[]),
        ], &[], false);
        let natives = Natives::read(br#"{"natives": [{"hash": "0x1", "name": "NS::N", "rva": "0x1234"}]}"#).unwrap();
        let text = Script::read(&file).unwrap().program(&natives).unwrap();
        for part in ["func f_0() {\n    local_2 = 7;\n    NS::N((local_1 + 3), 1.5f);\n", "    if (!arg_0 == (f32)arg_1) goto L_", "    push arg_0;\n    move_place 04;\n}\n\nfunc f_", "    return arg_1;\n}\n"] {
            assert!(text.contains(part), "{part}\nis not in\n{text}");
        }
    }

    /// Every script of the game can be listed and made readable.
    #[test]
    #[ignore = "reads the game: NYXARA_GAME_DIR=... cargo test --release -- --ignored"]
    fn real_scripts_read() {
        let Some((folder, ctx)) = nyxara_core::testing::game() else { return };
        let mut count = 0;
        for archive in ctx.archives(&folder).unwrap() {
            for entry in archive.entries.iter().filter(|entry| entry.kind == Some(89)) {
                let bytes = archive.read(&ctx.exe, entry).unwrap();
                let script = Script::read(&bytes).unwrap_or_else(|error| panic!("{}: {error:#}", ctx.name(entry)));
                assert!(script.listing(Natives::usual()).is_ok() && script.program(Natives::usual()).is_ok());
                count += 1;
            }
        }
        assert_eq!(count, 746);
    }
}
