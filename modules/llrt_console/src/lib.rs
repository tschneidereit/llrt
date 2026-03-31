// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
use std::{
    collections::HashMap,
    io::{stderr, stdout, IsTerminal, Write},
    time::Instant,
    sync::Mutex,
};

use llrt_logging::{build_formatted_string, FormatOptions, NEWLINE};
use llrt_utils::module::{export_default, ModuleInfo};
use once_cell::sync::Lazy;
use rquickjs::{
    atom::PredefinedAtom,
    convert::Coerced,
    module::{Declarations, Exports, ModuleDef},
    object::Property,
    prelude::{Func, Opt, Rest},
    Class, Ctx, Object, Result, Value,
};

static COUNTERS: Lazy<Mutex<HashMap<String, u64>>> = Lazy::new(|| Mutex::new(HashMap::new()));
static TIMERS: Lazy<Mutex<HashMap<String, Instant>>> = Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(rquickjs::class::Trace, rquickjs::JsLifetime)]
#[rquickjs::class]
pub struct Console {}

impl Default for Console {
    fn default() -> Self {
        Self::new()
    }
}

#[rquickjs::methods(rename_all = "camelCase")]
impl Console {
    #[qjs(constructor)]
    pub fn new() -> Self {
        // We ignore the parameters for now since we don't support stream
        Self {}
    }

    pub fn log<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log(ctx, args)
    }
    pub fn clear(&self) {
        clear()
    }
    pub fn debug<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log_debug(ctx, args)
    }
    pub fn info<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log(ctx, args)
    }
    pub fn trace<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log_trace(ctx, args)
    }
    pub fn error<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log_error(ctx, args)
    }
    pub fn warn<'js>(&self, ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
        log_warn(ctx, args)
    }
    pub fn assert<'js>(
        &self,
        ctx: Ctx<'js>,
        expression: bool,
        args: Rest<Value<'js>>,
    ) -> Result<()> {
        log_assert(ctx, expression, args)
    }
    pub fn count(&self, label: Opt<Coerced<String>>) {
        count(label)
    }
    pub fn count_reset(&self, label: Opt<Coerced<String>>) {
        count_reset(label)
    }
    pub fn time(&self, label: Opt<Coerced<String>>) {
        time(label)
    }
    pub fn time_log(&self, label: Opt<Coerced<String>>, args: Rest<Value<'_>>) -> Result<()> {
        time_log(label, args)
    }
    pub fn time_end(&self, label: Opt<Coerced<String>>) {
        time_end(label)
    }
}

pub fn log_fatal<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stderr(), &ctx, args)
}

pub fn log_error<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stderr(), &ctx, args)
}

fn log_warn<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stderr(), &ctx, args)
}

fn log_debug<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stdout(), &ctx, args)
}

fn log_trace<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stdout(), &ctx, args)
}

fn log_assert<'js>(ctx: Ctx<'js>, expression: bool, args: Rest<Value<'js>>) -> Result<()> {
    if !expression {
        write_log(stderr(), &ctx, args)?;
    }
    Ok(())
}

fn log<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<()> {
    write_log(stdout(), &ctx, args)
}

fn get_count_label(label: Opt<Coerced<String>>) -> String {
    label
        .0
        .map(|s| s.0)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "default".to_string())
}

fn count(label: Opt<Coerced<String>>) {
    let label = get_count_label(label);
    let mut counters = COUNTERS.lock().unwrap_or_else(|e| e.into_inner());
    let next = counters
        .get(&label)
        .copied()
        .unwrap_or(0)
        .saturating_add(1);
    counters.insert(label.clone(), next);

    let _ = writeln!(stdout(), "{}: {}", label, next);
}

fn count_reset(label: Opt<Coerced<String>>) {
    let label = get_count_label(label);
    let mut counters = COUNTERS.lock().unwrap_or_else(|e| e.into_inner());
    counters.remove(&label);
}

fn time(label: Opt<Coerced<String>>) {
    let label = get_count_label(label);
    let mut timers = TIMERS.lock().unwrap_or_else(|e| e.into_inner());
    timers.insert(label, Instant::now());
}

fn elapsed_message(label: &str, elapsed_ms: u128) {
    let _ = writeln!(stdout(), "{}: {}ms", label, elapsed_ms);
}

fn time_log<'js>(label: Opt<Coerced<String>>, args: Rest<Value<'js>>) -> Result<()> {
    let label = get_count_label(label);
    let timers = TIMERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(started) = timers.get(&label) {
        elapsed_message(&label, started.elapsed().as_millis());
        if !args.is_empty() {
            let ctx = args[0].ctx().clone();
            write_log(stdout(), &ctx, args)?;
        }
    }
    Ok(())
}

fn time_end(label: Opt<Coerced<String>>) {
    let label = get_count_label(label);
    let mut timers = TIMERS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(started) = timers.remove(&label) {
        elapsed_message(&label, started.elapsed().as_millis());
    }
}

fn clear() {
    let _ = stdout().write_all(b"\x1b[1;1H\x1b[0J");
}

fn write_log<'js, T>(mut output: T, ctx: &Ctx<'js>, args: Rest<Value<'js>>) -> Result<()>
where
    T: Write + IsTerminal,
{
    let is_tty = output.is_terminal();
    let mut result = String::new();

    let mut options = FormatOptions::new(ctx, is_tty, true)?;
    build_formatted_string(&mut result, ctx, args, &mut options)?;

    result.push(NEWLINE);

    //we don't care if output is interrupted
    let _ = output.write_all(result.as_bytes());

    Ok(())
}

pub struct ConsoleModule;

impl ModuleDef for ConsoleModule {
    fn declare(declare: &Declarations) -> Result<()> {
        declare.declare(stringify!(Console))?;
        declare.declare("count")?;
        declare.declare("countReset")?;
        declare.declare("time")?;
        declare.declare("timeLog")?;
        declare.declare("timeEnd")?;
        declare.declare("default")?;

        Ok(())
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>) -> Result<()> {
        export_default(ctx, exports, |default| {
            Class::<Console>::define(default)?;

            Ok(())
        })
    }
}

impl From<ConsoleModule> for ModuleInfo<ConsoleModule> {
    fn from(val: ConsoleModule) -> Self {
        ModuleInfo {
            name: "console",
            module: val,
        }
    }
}

pub fn init(ctx: &Ctx<'_>) -> Result<()> {
    let globals = ctx.globals();

    let console = Object::new(ctx.clone())?;

    console.prop(
        "assert",
        Property::from(Func::from(log_assert)).configurable().writable(),
    )?;
    console.prop(
        "clear",
        Property::from(Func::from(clear)).configurable().writable(),
    )?;
    console.prop(
        "count",
        Property::from(Func::from(count)).configurable().writable(),
    )?;
    console.prop(
        "countReset",
        Property::from(Func::from(count_reset)).configurable().writable(),
    )?;
    console.prop(
        "debug",
        Property::from(Func::from(log_debug)).configurable().writable(),
    )?;
    console.prop(
        "error",
        Property::from(Func::from(log_error)).configurable().writable(),
    )?;
    console.prop(
        "info",
        Property::from(Func::from(log)).configurable().writable(),
    )?;
    console.prop(
        "log",
        Property::from(Func::from(log)).configurable().writable(),
    )?;
    console.prop(
        "trace",
        Property::from(Func::from(log_trace)).configurable().writable(),
    )?;
    console.prop(
        "time",
        Property::from(Func::from(time)).configurable().writable(),
    )?;
    console.prop(
        "timeLog",
        Property::from(Func::from(time_log)).configurable().writable(),
    )?;
    console.prop(
        "timeEnd",
        Property::from(Func::from(time_end)).configurable().writable(),
    )?;
    console.prop(
        "warn",
        Property::from(Func::from(log_warn)).configurable().writable(),
    )?;

    console.prop(
        PredefinedAtom::SymbolToStringTag,
        Property::from("console").configurable(),
    )?;

    globals.prop(
        "console",
        Property::from(console.clone()).configurable().writable(),
    )?;

    let _: () = ctx.eval(
        r#"
            const namespacePrototype = Object.create(Object.prototype);
            Object.setPrototypeOf(console, namespacePrototype);

            for (const key of [
                'assert','clear','count','countReset','debug','error','info','log','trace','time','timeLog','timeEnd','warn'
            ]) {
                const value = console[key];
                Object.defineProperty(console, key, {
                    value,
                    configurable: true,
                    writable: true,
                    enumerable: false,
                });
            }
        "#,
    )?;

    Ok(())
}
