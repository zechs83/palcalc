//! Writes made-up GVAS data for the tests, byte for byte in the layout the readers expect.

/// A made-up ID: 16 different bytes starting at `n`.
pub fn id(n: u8) -> [u8; 16] {
    std::array::from_fn(|i| n.wrapping_mul(16).wrapping_add(i as u8))
}

#[derive(Default)]
pub struct W {
    pub buf: Vec<u8>,
}

impl W {
    pub fn new() -> Self {
        W::default()
    }

    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(v);
        self
    }
    pub fn guid(&mut self, v: [u8; 16]) -> &mut Self {
        self.bytes(&v)
    }
    pub fn opt_guid(&mut self, v: Option<[u8; 16]>) -> &mut Self {
        match v {
            Some(v) => self.u8(1).guid(v),
            None => self.u8(0),
        }
    }

    /// Text: single bytes when it's ASCII, UTF-16 otherwise.
    pub fn str(&mut self, s: &str) -> &mut Self {
        if s.is_empty() {
            self.i32(0)
        } else if s.is_ascii() {
            self.i32(s.len() as i32 + 1).bytes(s.as_bytes()).u8(0)
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            self.i32(-(units.len() as i32 + 1));
            for u in units {
                self.u16(u);
            }
            self.u16(0)
        }
    }

    /// Single-byte text with any bytes (above 127 too).
    pub fn raw_str(&mut self, s: &[u8]) -> &mut Self {
        self.i32(s.len() as i32 + 1).bytes(s).u8(0)
    }

    pub fn transform(&mut self, seed: f64) -> &mut Self {
        for i in 0..10 {
            self.f64(seed + i as f64 * 0.25);
        }
        self
    }

    pub fn header(&mut self) -> &mut Self {
        self.i32(0x53415647).i32(3).i32(522).i32(1009);
        self.u16(5).u16(1).u16(1).u32(0).str("++UE5+Release-5.1");
        self.i32(3)
            .u32(2)
            .guid(id(200))
            .i32(7)
            .guid(id(201))
            .i32(-1);
        self.str("/Script/Pal.PalWorldSaveGame")
    }

    /// A property: its name, type, size, the type's header, then the value. The size counts
    /// the value only.
    pub fn prop(
        &mut self,
        name: &str,
        type_name: &str,
        header: impl FnOnce(&mut W),
        value: impl FnOnce(&mut W),
    ) -> &mut Self {
        self.str(name).str(type_name);
        let size_at = self.buf.len();
        self.u64(0);
        header(self);
        let start = self.buf.len();
        value(self);
        let size = (self.buf.len() - start) as u64;
        self.buf[size_at..size_at + 8].copy_from_slice(&size.to_le_bytes());
        self
    }

    pub fn none(&mut self) -> &mut Self {
        self.str("None")
    }

    pub fn int(&mut self, name: &str, v: i32) -> &mut Self {
        self.prop(
            name,
            "IntProperty",
            |w| {
                w.opt_guid(None);
            },
            |w| {
                w.i32(v);
            },
        )
    }

    pub fn name(&mut self, name: &str, v: &str) -> &mut Self {
        self.prop(
            name,
            "NameProperty",
            |w| {
                w.opt_guid(None);
            },
            |w| {
                w.str(v);
            },
        )
    }

    pub fn text(&mut self, name: &str, v: &str) -> &mut Self {
        self.prop(
            name,
            "StrProperty",
            |w| {
                w.opt_guid(None);
            },
            |w| {
                w.str(v);
            },
        )
    }

    pub fn boolean(&mut self, name: &str, v: bool) -> &mut Self {
        self.prop(
            name,
            "BoolProperty",
            |w| {
                w.u8(v as u8).opt_guid(None);
            },
            |_| {},
        )
    }

    pub fn enumeration(&mut self, name: &str, enum_type: &str, v: &str) -> &mut Self {
        self.prop(
            name,
            "EnumProperty",
            |w| {
                w.str(enum_type).opt_guid(None);
            },
            |w| {
                w.str(v);
            },
        )
    }

    pub fn byte(&mut self, name: &str, v: u8) -> &mut Self {
        self.prop(
            name,
            "ByteProperty",
            |w| {
                w.str("None").opt_guid(None);
            },
            |w| {
                w.u8(v);
            },
        )
    }

    /// A structure property of `struct_type`; `value` writes its value.
    pub fn structure(
        &mut self,
        name: &str,
        struct_type: &str,
        value: impl FnOnce(&mut W),
    ) -> &mut Self {
        self.prop(
            name,
            "StructProperty",
            |w| {
                w.str(struct_type).guid([0; 16]).opt_guid(None);
            },
            value,
        )
    }

    /// A structure holding a property list.
    pub fn object(
        &mut self,
        name: &str,
        struct_type: &str,
        props: impl FnOnce(&mut W),
    ) -> &mut Self {
        self.structure(name, struct_type, |w| {
            props(w);
            w.none();
        })
    }

    pub fn guid_struct(&mut self, name: &str, v: [u8; 16]) -> &mut Self {
        self.structure(name, "Guid", |w| {
            w.guid(v);
        })
    }

    pub fn byte_array(&mut self, name: &str, v: &[u8]) -> &mut Self {
        self.prop(
            name,
            "ArrayProperty",
            |w| {
                w.str("ByteProperty").opt_guid(None);
            },
            |w| {
                w.u32(v.len() as u32).bytes(v);
            },
        )
    }

    /// A list of structures; `entry(w, i)` writes entry `i`'s value.
    pub fn struct_array(
        &mut self,
        name: &str,
        type_name: &str,
        count: u32,
        mut entry: impl FnMut(&mut W, u32),
    ) -> &mut Self {
        self.prop(
            name,
            "ArrayProperty",
            |w| {
                w.str("StructProperty").opt_guid(None);
            },
            |w| {
                w.u32(count)
                    .str(name)
                    .str("StructProperty")
                    .u64(0)
                    .str(type_name);
                w.guid(id(77)).u8(0);
                for i in 0..count {
                    entry(w, i);
                }
            },
        )
    }

    /// A map; `entries(w)` writes the entries after the count.
    pub fn map(
        &mut self,
        name: &str,
        key_type: &str,
        value_type: &str,
        count: u32,
        entries: impl FnOnce(&mut W),
    ) -> &mut Self {
        self.prop(
            name,
            "MapProperty",
            |w| {
                w.str(key_type).str(value_type).opt_guid(None);
            },
            |w| {
                w.u32(0).u32(count);
                entries(w);
            },
        )
    }

    /// A set; `entries(w)` writes the entries after the count.
    pub fn set(
        &mut self,
        name: &str,
        set_type: &str,
        count: u32,
        entries: impl FnOnce(&mut W),
    ) -> &mut Self {
        self.prop(
            name,
            "SetProperty",
            |w| {
                w.str(set_type).opt_guid(None);
            },
            |w| {
                w.u32(0).u32(count);
                entries(w);
            },
        )
    }
}
