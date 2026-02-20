// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
use llrt_utils::module::ModuleInfo;
use rquickjs::{
    module::{Declarations, Exports, ModuleDef},
    prelude::Opt,
    Ctx, Exception, Function, Object, Result, Type, Value,
};

fn ok<'js>(ctx: Ctx<'js>, value: Value<'js>, message: Opt<Value<'js>>) -> Result<()> {
    match value.type_of() {
        Type::Bool => {
            if value.as_bool().unwrap() {
                return Ok(());
            }
        },
        Type::Float | Type::Int => {
            if value.as_number().unwrap() != 0.0 {
                return Ok(());
            }
        },
        Type::String => {
            if !value.as_string().unwrap().to_string().unwrap().is_empty() {
                return Ok(());
            }
        },
        Type::Array
        | Type::BigInt
        | Type::Constructor
        | Type::Exception
        | Type::Function
        | Type::Symbol
        | Type::Object => {
            return Ok(());
        },
        _ => {},
    }

    if let Some(obj) = message.0 {
        match obj.type_of() {
            Type::String => {
                let msg = obj.as_string().unwrap().to_string().unwrap();
                return Err(Exception::throw_message(&ctx, &msg));
            },
            Type::Exception => return Err(obj.as_exception().cloned().unwrap().throw()),
            _ => {},
        };
    }

    Err(Exception::throw_message(
        &ctx,
        "AssertionError: The expression was evaluated to a falsy value",
    ))
}

fn strict_equal<'js>(
    ctx: Ctx<'js>,
    actual: Value<'js>,
    expected: Value<'js>,
    message: Opt<Value<'js>>,
) -> Result<()> {
    let object: Object = ctx.globals().get("Object")?;
    let object_is: Function = object.get("is")?;
    let is_equal: bool = object_is.call((actual, expected))?;

    if is_equal {
        return Ok(());
    }

    if let Some(obj) = message.0 {
        match obj.type_of() {
            Type::String => {
                let msg = obj.as_string().unwrap().to_string().unwrap();
                return Err(Exception::throw_message(&ctx, &msg));
            },
            Type::Exception => return Err(obj.as_exception().cloned().unwrap().throw()),
            _ => {},
        };
    }

    Err(Exception::throw_message(
        &ctx,
        "AssertionError: Expected values to be strictly equal",
    ))
}

fn not_strict_equal<'js>(
    ctx: Ctx<'js>,
    actual: Value<'js>,
    expected: Value<'js>,
    message: Opt<Value<'js>>,
) -> Result<()> {
    let object: Object = ctx.globals().get("Object")?;
    let object_is: Function = object.get("is")?;
    let is_equal: bool = object_is.call((actual, expected))?;

    if !is_equal {
        return Ok(());
    }

    if let Some(obj) = message.0 {
        match obj.type_of() {
            Type::String => {
                let msg = obj.as_string().unwrap().to_string().unwrap();
                return Err(Exception::throw_message(&ctx, &msg));
            },
            Type::Exception => return Err(obj.as_exception().cloned().unwrap().throw()),
            _ => {},
        };
    }

    Err(Exception::throw_message(
        &ctx,
        "AssertionError: Expected values to be strictly different",
    ))
}

pub struct AssertModule;

impl ModuleDef for AssertModule {
    fn declare(declare: &Declarations) -> Result<()> {
        declare.declare("ok")?;
        declare.declare("strictEqual")?;
        declare.declare("equal")?;
        declare.declare("notStrictEqual")?;
        declare.declare("notEqual")?;

        declare.declare("default")?;
        Ok(())
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &Exports<'js>) -> Result<()> {
        let ok_function = Function::new(ctx.clone(), ok)?.with_name("ok")?;
        let strict_equal_function =
            Function::new(ctx.clone(), strict_equal)?.with_name("strictEqual")?;
        let not_strict_equal_function =
            Function::new(ctx.clone(), not_strict_equal)?.with_name("notStrictEqual")?;

        ok_function.set("ok", ok_function.clone())?;
        ok_function.set("strictEqual", strict_equal_function.clone())?;
        ok_function.set("equal", strict_equal_function.clone())?;
        ok_function.set("notStrictEqual", not_strict_equal_function.clone())?;
        ok_function.set("notEqual", not_strict_equal_function.clone())?;

        exports.export("ok", ok_function.clone())?;
        exports.export("strictEqual", strict_equal_function.clone())?;
        exports.export("equal", strict_equal_function)?;
        exports.export("notStrictEqual", not_strict_equal_function.clone())?;
        exports.export("notEqual", not_strict_equal_function)?;
        exports.export("default", ok_function)?;
        Ok(())
    }
}

impl From<AssertModule> for ModuleInfo<AssertModule> {
    fn from(val: AssertModule) -> Self {
        ModuleInfo {
            name: "assert",
            module: val,
        }
    }
}
