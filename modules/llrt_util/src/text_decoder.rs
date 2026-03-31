// Copyright Amazon.com, Inc. or its affiliates. All Rights Reserved.
// SPDX-License-Identifier: Apache-2.0
use std::cell::RefCell;

use llrt_encoding::Encoder;
use llrt_utils::{bytes::ObjectBytes, object::ObjectExt, result::ResultExt};
use rquickjs::{atom::PredefinedAtom, function::Opt, Ctx, Object, Result, Value};

#[rquickjs::class]
#[derive(rquickjs::class::Trace, rquickjs::JsLifetime)]
pub struct TextDecoder {
    #[qjs(skip_trace)]
    encoder: Encoder,
    fatal: bool,
    ignore_bom: bool,
    #[qjs(skip_trace)]
    pending: RefCell<Vec<u8>>,
}

#[rquickjs::methods]
impl<'js> TextDecoder {
    #[qjs(constructor)]
    pub fn new(ctx: Ctx<'js>, label: Opt<String>, options: Opt<Object<'js>>) -> Result<Self> {
        let mut fatal = false;
        let mut ignore_bom = false;

        let encoder = Encoder::from_optional_str(label.as_deref()).or_throw_range(&ctx, "")?;

        if let Some(options) = options.0 {
            if let Some(opt) = options.get_optional("fatal")? {
                fatal = opt;
            }
            if let Some(opt) = options.get_optional("ignoreBOM")? {
                ignore_bom = opt;
            }
        }

        Ok(TextDecoder {
            encoder,
            fatal,
            ignore_bom,
            pending: RefCell::new(Vec::new()),
        })
    }

    #[qjs(get)]
    fn encoding(&self) -> &str {
        self.encoder.as_label()
    }

    #[qjs(get)]
    fn fatal(&self) -> bool {
        self.fatal
    }

    #[qjs(get, rename = "ignoreBOM")]
    fn ignore_bom(&self) -> bool {
        self.ignore_bom
    }

    #[qjs(get, rename = PredefinedAtom::SymbolToStringTag)]
    pub fn to_string_tag(&self) -> &'static str {
        stringify!(TextDecoder)
    }

    pub fn decode(
        &self,
        ctx: Ctx<'js>,
        input: Opt<Value<'js>>,
        options: Opt<Value<'js>>,
    ) -> Result<String> {
        let mut stream = false;
        if let Some(options) = options.0 {
            if let Some(options) = options.as_object() {
                if let Some(opt) = options.get_optional("stream")? {
                    stream = opt;
                }
            }
        }

        let bytes = if let Some(input) = input.0 {
            ObjectBytes::from(&ctx, &input)?
        } else {
            ObjectBytes::Vec(Vec::new())
        };
        let mut data = self.pending.borrow().clone();
        data.extend_from_slice(bytes.as_bytes(&ctx)?);

        if self.encoder == Encoder::Utf8 {
            if stream {
                return decode_utf8_streaming(&ctx, self.fatal, &self.pending, data);
            }

            self.pending.borrow_mut().clear();

            return if self.fatal {
                String::from_utf8(data).or_throw_type(&ctx, "")
            } else {
                Ok(String::from_utf8_lossy(&data).to_string())
            };
        }

        self.pending.borrow_mut().clear();

        let bytes = data.as_slice();
        let start_pos = if !self.ignore_bom {
            match (&self.encoder, bytes.get(..3)) {
                (Encoder::Utf16le, Some([0xFF, 0xFE, ..])) => 2,
                (Encoder::Utf16be, Some([0xFE, 0xFF, ..])) => 2,
                (Encoder::Utf8, Some([0xEF, 0xBB, 0xBF])) => 3,
                _ => 0,
            }
        } else {
            0
        };

        self.encoder
            .encode_to_string(&bytes[start_pos..], !self.fatal)
            .or_throw_type(&ctx, "")
    }
}

fn decode_utf8_streaming(
    ctx: &Ctx<'_>,
    fatal: bool,
    pending: &RefCell<Vec<u8>>,
    data: Vec<u8>,
) -> Result<String> {
    match std::str::from_utf8(&data) {
        Ok(valid) => {
            pending.borrow_mut().clear();
            Ok(valid.to_string())
        },
        Err(err) if err.error_len().is_none() => {
            let split = err.valid_up_to();
            *pending.borrow_mut() = data[split..].to_vec();

            let prefix = &data[..split];
            if fatal {
                std::str::from_utf8(prefix)
                    .map(|s| s.to_string())
                    .or_throw_type(ctx, "")
            } else {
                Ok(String::from_utf8_lossy(prefix).to_string())
            }
        },
        Err(_) => {
            pending.borrow_mut().clear();
            if fatal {
                String::from_utf8(data).or_throw_type(ctx, "")
            } else {
                Ok(String::from_utf8_lossy(&data).to_string())
            }
        },
    }
}
