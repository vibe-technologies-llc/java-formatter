const MAGIC: u32 = 0xCAFE_BABE;
const ACC_PUBLIC: u16 = 0x0001;
const ACC_PRIVATE: u16 = 0x0002;
const ACC_PROTECTED: u16 = 0x0004;
const ACC_STATIC: u16 = 0x0008;
const ACC_INTERFACE: u16 = 0x0200;
const ACC_ABSTRACT: u16 = 0x0400;
const ACC_SYNTHETIC: u16 = 0x1000;
const ACC_ANNOTATION: u16 = 0x2000;
const TAG_UTF8: u8 = 1;
const TAG_CLASS: u8 = 7;
const INNER_CLASSES: &str = "InnerClasses";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassInfo {
    pub name: String,
    pub access: u16,
    pub super_class: Option<String>,
    pub interfaces: Vec<String>,
    pub nested: Vec<Nested>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nested {
    pub binary: String,
    pub outer: String,
    pub name: String,
    pub access: u16,
}

impl Nested {
    #[must_use]
    pub const fn is_public(&self) -> bool {
        self.access & ACC_PUBLIC != 0
    }

    #[must_use]
    pub const fn is_private(&self) -> bool {
        self.access & ACC_PRIVATE != 0
    }

    #[must_use]
    pub const fn is_protected(&self) -> bool {
        self.access & ACC_PROTECTED != 0
    }

    #[must_use]
    pub const fn is_static(&self) -> bool {
        self.access & ACC_STATIC != 0
    }

    #[must_use]
    pub const fn is_synthetic(&self) -> bool {
        self.access & ACC_SYNTHETIC != 0
    }
}

impl ClassInfo {
    #[must_use]
    pub fn is_interface(&self) -> bool {
        self.access & ACC_INTERFACE != 0
    }

    pub fn members(&self) -> impl Iterator<Item = &Nested> {
        self.nested
            .iter()
            .filter(|nested| nested.outer == self.name)
    }

    #[must_use]
    pub fn canonical(&self, binary: &str) -> String {
        let mut names = Vec::new();
        let mut current = binary;

        while names.len() <= self.nested.len() {
            let Some(nested) = self.nested.iter().find(|nested| nested.binary == current) else {
                break;
            };

            names.push(nested.name.as_str());
            current = &nested.outer;
        }

        names.push(current);
        names.reverse();
        names.join(".").replace('/', ".")
    }
}

struct Pool {
    utf8: Vec<Option<String>>,
    classes: Vec<Option<u16>>,
}

impl Pool {
    fn utf8(&self, index: u16) -> Option<&str> {
        self.utf8.get(usize::from(index))?.as_deref()
    }

    fn class(&self, index: u16) -> Option<&str> {
        self.utf8(self.classes.get(usize::from(index)).copied().flatten()?)
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(count)?;
        let slice = self.bytes.get(self.pos..end)?;

        self.pos = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    fn u16(&mut self) -> Option<u16> {
        self.take(2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|bytes| u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn skip_attributes(&mut self) -> Option<()> {
        for _ in 0..self.u16()? {
            self.u16()?;

            let length = usize::try_from(self.u32()?).ok()?;

            self.take(length)?;
        }
        Some(())
    }

    fn skip_members(&mut self) -> Option<()> {
        for _ in 0..self.u16()? {
            self.take(6)?;
            self.skip_attributes()?;
        }
        Some(())
    }
}

pub fn annotation_elements(bytes: &[u8]) -> Option<Vec<String>> {
    let mut reader = Reader { bytes, pos: 0 };

    if reader.u32()? != MAGIC {
        return None;
    }

    reader.take(4)?;

    let pool = constant_pool(&mut reader)?;
    let access = reader.u16()?;

    if access & ACC_ANNOTATION == 0 {
        return None;
    }

    reader.take(4)?;

    let interfaces = usize::from(reader.u16()?);

    reader.take(interfaces.checked_mul(2)?)?;
    reader.skip_members()?;

    let mut elements = Vec::new();

    for _ in 0..reader.u16()? {
        let flags = reader.u16()?;
        let name = reader.u16()?;

        reader.u16()?;
        reader.skip_attributes()?;

        if flags & ACC_ABSTRACT != 0 && flags & ACC_STATIC == 0 {
            elements.push(pool.utf8(name)?.to_owned());
        }
    }
    Some(elements)
}

pub fn is_public(bytes: &[u8]) -> Option<bool> {
    let mut reader = Reader { bytes, pos: 0 };

    if reader.u32()? != MAGIC {
        return None;
    }

    reader.take(4)?;
    constant_pool(&mut reader)?;
    Some(reader.u16()? & ACC_PUBLIC != 0)
}

pub fn class_info(bytes: &[u8]) -> Option<ClassInfo> {
    let mut reader = Reader { bytes, pos: 0 };

    if reader.u32()? != MAGIC {
        return None;
    }

    reader.take(4)?;

    let pool = constant_pool(&mut reader)?;
    let access = reader.u16()?;
    let name = pool.class(reader.u16()?)?.to_owned();
    let super_index = reader.u16()?;

    let super_class = match super_index {
        0 => None,
        index => Some(pool.class(index)?.to_owned()),
    };
    let mut interfaces = Vec::new();

    for _ in 0..reader.u16()? {
        interfaces.push(pool.class(reader.u16()?)?.to_owned());
    }

    reader.skip_members()?;
    reader.skip_members()?;

    let mut nested = Vec::new();

    for _ in 0..reader.u16()? {
        let attribute = reader.u16()?;
        let length = usize::try_from(reader.u32()?).ok()?;
        let body = reader.take(length)?;

        if pool.utf8(attribute) == Some(INNER_CLASSES) {
            nested.extend(inner_classes(&pool, body)?);
        }
    }
    Some(ClassInfo {
        name,
        access,
        super_class,
        interfaces,
        nested,
    })
}

fn inner_classes(pool: &Pool, body: &[u8]) -> Option<Vec<Nested>> {
    let mut reader = Reader {
        bytes: body,
        pos: 0,
    };
    let mut nested = Vec::new();

    for _ in 0..reader.u16()? {
        let inner = reader.u16()?;
        let outer = reader.u16()?;
        let name = reader.u16()?;
        let access = reader.u16()?;

        if outer == 0 || name == 0 {
            continue;
        }

        nested.push(Nested {
            binary: pool.class(inner)?.to_owned(),
            outer: pool.class(outer)?.to_owned(),
            name: pool.utf8(name)?.to_owned(),
            access,
        });
    }
    Some(nested)
}

fn constant_pool(reader: &mut Reader<'_>) -> Option<Pool> {
    let count = usize::from(reader.u16()?);
    let mut pool = Pool {
        utf8: vec![None; count.max(1)],
        classes: vec![None; count.max(1)],
    };
    let mut index = 1;

    while index < count {
        let tag = reader.u8()?;
        let width = match tag {
            TAG_UTF8 => {
                let length = usize::from(reader.u16()?);

                pool.utf8[index] = std::str::from_utf8(reader.take(length)?)
                    .ok()
                    .map(str::to_owned);
                0
            }

            TAG_CLASS => {
                pool.classes[index] = Some(reader.u16()?);
                0
            }

            8 | 16 | 19 | 20 => 2,
            15 => 3,
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => 4,

            5 | 6 => {
                reader.take(8)?;
                index += 2;
                continue;
            }

            _ => return None,
        };

        reader.take(width)?;
        index += 1;
    }
    Some(pool)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct ClassBuilder {
        pool: Vec<u8>,
        count: u16,
    }

    impl ClassBuilder {
        fn utf8(&mut self, text: &str) -> u16 {
            let index = self.count;

            self.pool.push(TAG_UTF8);
            self.pool
                .extend_from_slice(&u16::try_from(text.len()).unwrap().to_be_bytes());
            self.pool.extend_from_slice(text.as_bytes());
            self.count += 1;
            index
        }

        fn class(&mut self, name: &str) -> u16 {
            let utf8 = self.utf8(name);
            let index = self.count;

            self.pool.push(7);
            self.pool.extend_from_slice(&utf8.to_be_bytes());
            self.count += 1;
            index
        }
    }

    pub fn class_file(binary_name: &str, access: u16, methods: &[(u16, &str)]) -> Vec<u8> {
        let mut builder = ClassBuilder {
            pool: Vec::new(),
            count: 1,
        };

        let this = builder.class(binary_name);
        let object = builder.class("java/lang/Object");
        let descriptor = builder.utf8("()I");

        builder.pool.push(5);
        builder.pool.extend_from_slice(&7_i64.to_be_bytes());
        builder.count += 2;

        let names: Vec<(u16, u16)> = methods
            .iter()
            .map(|(flags, name)| (*flags, builder.utf8(name)))
            .collect();
        let mut out = Vec::new();

        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 61]);
        out.extend_from_slice(&builder.count.to_be_bytes());
        out.extend_from_slice(&builder.pool);
        out.extend_from_slice(&access.to_be_bytes());
        out.extend_from_slice(&this.to_be_bytes());
        out.extend_from_slice(&object.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&u16::try_from(names.len()).unwrap().to_be_bytes());

        for (flags, name) in names {
            out.extend_from_slice(&flags.to_be_bytes());
            out.extend_from_slice(&name.to_be_bytes());
            out.extend_from_slice(&descriptor.to_be_bytes());
            out.extend_from_slice(&[0, 0]);
        }

        out.extend_from_slice(&[0, 0]);
        out
    }

    pub struct TypeShape<'a> {
        pub access: u16,
        pub super_class: Option<&'a str>,
        pub interfaces: &'a [&'a str],
        pub nested: &'a [(&'a str, &'a str, &'a str, u16)],
    }

    pub fn type_file(binary_name: &str, shape: &TypeShape<'_>) -> Vec<u8> {
        let mut builder = ClassBuilder {
            pool: Vec::new(),
            count: 1,
        };

        let this = builder.class(binary_name);
        let super_class = shape.super_class.map_or(0, |name| builder.class(name));
        let interfaces: Vec<u16> = shape
            .interfaces
            .iter()
            .map(|name| builder.class(name))
            .collect();
        let attribute = builder.utf8(INNER_CLASSES);
        let nested: Vec<[u16; 4]> = shape
            .nested
            .iter()
            .map(|(inner, outer, name, access)| {
                [
                    builder.class(inner),
                    builder.class(outer),
                    builder.utf8(name),
                    *access,
                ]
            })
            .collect();
        let mut out = Vec::new();

        out.extend_from_slice(&MAGIC.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 61]);
        out.extend_from_slice(&builder.count.to_be_bytes());
        out.extend_from_slice(&builder.pool);
        out.extend_from_slice(&shape.access.to_be_bytes());
        out.extend_from_slice(&this.to_be_bytes());
        out.extend_from_slice(&super_class.to_be_bytes());
        out.extend_from_slice(&u16::try_from(interfaces.len()).unwrap().to_be_bytes());

        for interface in interfaces {
            out.extend_from_slice(&interface.to_be_bytes());
        }

        out.extend_from_slice(&[0, 0, 0, 0, 0, 1]);
        out.extend_from_slice(&attribute.to_be_bytes());
        out.extend_from_slice(&u32::try_from(2 + 8 * nested.len()).unwrap().to_be_bytes());
        out.extend_from_slice(&u16::try_from(nested.len()).unwrap().to_be_bytes());

        for entry in nested {
            for value in entry {
                out.extend_from_slice(&value.to_be_bytes());
            }
        }
        out
    }

    pub fn annotation(binary_name: &str, elements: &[&str]) -> Vec<u8> {
        let methods: Vec<(u16, &str)> = elements.iter().map(|element| (0x0401, *element)).collect();

        class_file(binary_name, 0x2601, &methods)
    }

    #[test]
    fn elements_come_in_declaration_order() {
        let bytes = annotation("lib/Column", &["name", "nullable", "length"]);

        assert_eq!(
            annotation_elements(&bytes),
            Some(vec![
                "name".to_owned(),
                "nullable".to_owned(),
                "length".to_owned()
            ])
        );
    }

    #[test]
    fn plain_interfaces_and_static_methods_do_not_count() {
        let interface = class_file("lib/Plain", 0x0601, &[(0x0401, "a")]);
        let mixed = class_file("lib/Mixed", 0x2601, &[(0x0009, "helper"), (0x0401, "a")]);

        assert_eq!(annotation_elements(&interface), None);
        assert_eq!(annotation_elements(&mixed), Some(vec!["a".to_owned()]));
    }

    #[test]
    fn public_classes_are_told_apart_from_package_private_ones() {
        let public = class_file("lib/Open", 0x0021, &[]);
        let hidden = class_file("lib/Hidden", 0x0020, &[]);

        assert_eq!(is_public(&public), Some(true));
        assert_eq!(is_public(&hidden), Some(false));
        assert_eq!(is_public(&public[..12]), None);
        assert_eq!(is_public(b"PK\x03\x04"), None);
    }

    #[test]
    fn class_info_reads_supertypes_and_member_types() {
        let bytes = type_file(
            "lib/Outer",
            &TypeShape {
                access: 0x0021,
                super_class: Some("lib/Base$Deep"),
                interfaces: &["lib/Mixin"],
                nested: &[
                    ("lib/Outer$Open", "lib/Outer", "Open", 0x0009),
                    ("lib/Base$Deep", "lib/Base", "Deep", 0x0009),
                    ("lib/Other$Inner", "lib/Other", "Inner", 0x0009),
                ],
            },
        );

        let info = class_info(&bytes).unwrap();
        let members: Vec<&str> = info.members().map(|nested| nested.name.as_str()).collect();

        assert_eq!(info.name, "lib/Outer");
        assert_eq!(info.super_class.as_deref(), Some("lib/Base$Deep"));
        assert_eq!(info.interfaces, ["lib/Mixin"]);
        assert!(!info.is_interface());
        assert_eq!(members, ["Open"]);
        assert_eq!(info.canonical("lib/Base$Deep"), "lib.Base.Deep");
        assert_eq!(info.canonical("lib/Mixin"), "lib.Mixin");
        assert_eq!(
            class_info(&class_file("Root", 0x0021, &[])).unwrap().nested,
            []
        );

        for end in 0..bytes.len() {
            assert_eq!(class_info(&bytes[..end]), None, "{end}");
        }
    }

    #[test]
    fn truncated_or_foreign_bytes_are_rejected() {
        let bytes = annotation("lib/Column", &["name", "length"]);

        for end in 0..bytes.len() - 2 {
            assert_eq!(annotation_elements(&bytes[..end]), None, "{end}");
        }

        assert_eq!(annotation_elements(b"PK\x03\x04"), None);
    }

    proptest::proptest! {
        #[test]
        fn corrupted_class_files_never_panic(
            flips in proptest::collection::vec((0_usize..512, proptest::num::u8::ANY), 0..8),
            tail in proptest::collection::vec(proptest::num::u8::ANY, 0..64),
        ) {
            let mut bytes = annotation("lib/Column", &["name", "nullable", "length"]);

            for (at, value) in flips {
                let index = at % bytes.len();

                bytes[index] = value;
            }
            bytes.extend(tail);

            let _ = annotation_elements(&bytes);
            let _ = class_info(&bytes);
        }
    }
}
