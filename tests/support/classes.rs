use std::{fs::File, io::Write, path::Path};

use zip::{ZipWriter, write::SimpleFileOptions};

const ANNOTATION_ACCESS: u16 = 0x2601;
const ELEMENT_ACCESS: u16 = 0x0401;

fn utf8(pool: &mut Vec<u8>, text: &str) {
    pool.push(1);
    pool.extend_from_slice(
        &u16::try_from(text.len())
            .expect("short names")
            .to_be_bytes(),
    );
    pool.extend_from_slice(text.as_bytes());
}

pub fn annotation_class(binary_name: &str, elements: &[&str]) -> Vec<u8> {
    let mut pool = Vec::new();

    utf8(&mut pool, binary_name);
    pool.extend_from_slice(&[7, 0, 1]);
    utf8(&mut pool, "java/lang/Object");
    pool.extend_from_slice(&[7, 0, 3]);
    utf8(&mut pool, "()I");

    for element in elements {
        utf8(&mut pool, element);
    }

    let count = u16::try_from(6 + elements.len()).expect("few elements");
    let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61];

    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&pool);
    out.extend_from_slice(&ANNOTATION_ACCESS.to_be_bytes());
    out.extend_from_slice(&[0, 2, 0, 4, 0, 0, 0, 0]);
    out.extend_from_slice(
        &u16::try_from(elements.len())
            .expect("few elements")
            .to_be_bytes(),
    );

    for index in 0..elements.len() {
        let name = u16::try_from(6 + index).expect("few elements");

        out.extend_from_slice(&ELEMENT_ACCESS.to_be_bytes());
        out.extend_from_slice(&name.to_be_bytes());
        out.extend_from_slice(&[0, 5, 0, 0]);
    }

    out.extend_from_slice(&[0, 0]);
    out
}

pub fn plain_class(binary_name: &str, access: u16) -> Vec<u8> {
    let mut pool = Vec::new();

    utf8(&mut pool, binary_name);
    pool.extend_from_slice(&[7, 0, 1]);
    utf8(&mut pool, "java/lang/Object");
    pool.extend_from_slice(&[7, 0, 3]);

    let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61, 0, 5];

    out.extend_from_slice(&pool);
    out.extend_from_slice(&access.to_be_bytes());
    out.extend_from_slice(&[0, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0]);
    out
}

struct Pool {
    bytes: Vec<u8>,
    count: u16,
}

impl Pool {
    fn utf8(&mut self, text: &str) -> u16 {
        utf8(&mut self.bytes, text);
        self.count += 1;
        self.count - 1
    }

    fn class(&mut self, name: &str) -> u16 {
        let name = self.utf8(name);

        self.bytes.push(7);
        self.bytes.extend_from_slice(&name.to_be_bytes());
        self.count += 1;
        self.count - 1
    }
}

pub fn class_with_members(
    binary_name: &str,
    access: u16,
    super_class: &str,
    members: &[(&str, u16)],
) -> Vec<u8> {
    let mut pool = Pool {
        bytes: Vec::new(),
        count: 1,
    };

    let this = pool.class(binary_name);
    let parent = pool.class(super_class);
    let attribute = pool.utf8("InnerClasses");
    let entries: Vec<[u16; 4]> = members
        .iter()
        .map(|(name, flags)| {
            [
                pool.class(&format!("{binary_name}${name}")),
                this,
                pool.utf8(name),
                *flags,
            ]
        })
        .collect();
    let count = u16::try_from(entries.len()).expect("few members");
    let length = u32::from(count) * 8 + 2;
    let mut out = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 61];

    out.extend_from_slice(&pool.count.to_be_bytes());
    out.extend_from_slice(&pool.bytes);
    out.extend_from_slice(&access.to_be_bytes());
    out.extend_from_slice(&this.to_be_bytes());
    out.extend_from_slice(&parent.to_be_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 1]);
    out.extend_from_slice(&attribute.to_be_bytes());
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());

    for entry in entries {
        for value in entry {
            out.extend_from_slice(&value.to_be_bytes());
        }
    }
    out
}

pub fn write_jar(path: &Path, classes: &[(&str, Vec<u8>)]) {
    std::fs::create_dir_all(path.parent().expect("jars have parents")).expect("writable");

    let mut writer = ZipWriter::new(File::create(path).expect("writable"));

    for (name, bytes) in classes {
        writer
            .start_file(*name, SimpleFileOptions::default())
            .expect("writable");
        writer.write_all(bytes).expect("writable");
    }

    writer.finish().expect("writable");
}
