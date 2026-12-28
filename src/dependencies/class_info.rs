pub(super) const ACC_PUBLIC: u16 = 0x0001;
const ACC_PRIVATE: u16 = 0x0002;
const ACC_PROTECTED: u16 = 0x0004;
pub(super) const ACC_STATIC: u16 = 0x0008;
const ACC_INTERFACE: u16 = 0x0200;
const ACC_SYNTHETIC: u16 = 0x1000;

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
