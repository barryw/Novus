//! The object tree: attributes, parent/sibling/child links and properties.
//!
//! Version 3 has up to 255 objects with 32 attributes and 31 properties;
//! later versions have 65535 objects, 48 attributes and 63 properties.
//! Object 0 means "nothing": reads of it give zero and writes do nothing,
//! which is what the original interpreters did and some games rely on.

use super::machine::Machine;

/// A property found in an object's table.
struct Property {
    number: u16,
    length: usize,
    data: usize,
}

impl Machine<'_> {
    fn object(&self, object: u16) -> usize {
        let index = object as usize - 1;
        if self.version <= 3 {
            self.objects + 62 + 9 * index
        } else {
            self.objects + 126 + 14 * index
        }
    }

    /// Reads link `which` of an object: 0 parent, 1 sibling, 2 child.
    fn link(&self, object: u16, which: usize) -> u16 {
        if object == 0 {
            0
        } else if self.version <= 3 {
            self.byte(self.object(object) + 4 + which) as u16
        } else {
            self.word(self.object(object) + 6 + 2 * which)
        }
    }

    fn set_link(&mut self, object: u16, which: usize, value: u16) {
        if object == 0 {
        } else if self.version <= 3 {
            self.set_byte(self.object(object) + 4 + which, value as u8);
        } else {
            self.set_word(self.object(object) + 6 + 2 * which, value);
        }
    }

    pub fn parent(&self, object: u16) -> u16 {
        self.link(object, 0)
    }

    pub fn sibling(&self, object: u16) -> u16 {
        self.link(object, 1)
    }

    pub fn child(&self, object: u16) -> u16 {
        self.link(object, 2)
    }

    /// Address and bit mask of an attribute flag, if the object and
    /// attribute exist.
    fn attribute(&self, object: u16, attribute: u16) -> Option<(usize, u8)> {
        let count = if self.version <= 3 { 32 } else { 48 };
        (object != 0 && attribute < count).then(|| {
            (
                self.object(object) + attribute as usize / 8,
                0x80 >> (attribute % 8),
            )
        })
    }

    pub fn test_attribute(&self, object: u16, attribute: u16) -> bool {
        self.attribute(object, attribute)
            .is_some_and(|(address, mask)| self.byte(address) & mask != 0)
    }

    pub fn set_attribute(&mut self, object: u16, attribute: u16, on: bool) {
        if let Some((address, mask)) = self.attribute(object, attribute) {
            let flags = self.byte(address);
            self.set_byte(address, if on { flags | mask } else { flags & !mask });
        }
    }

    /// Detaches an object from its parent.
    pub fn remove_object(&mut self, object: u16) {
        let parent = self.parent(object);
        if parent == 0 {
            return;
        }
        let next = self.sibling(object);
        if self.child(parent) == object {
            self.set_link(parent, 2, next);
        } else {
            // Find the sibling before it. The bound stops a damaged tree
            // from looping for ever.
            let mut previous = self.child(parent);
            for _ in 0..0x10000 {
                if previous == 0 || self.sibling(previous) == object {
                    break;
                }
                previous = self.sibling(previous);
            }
            self.set_link(previous, 1, next);
        }
        self.set_link(object, 0, 0);
        self.set_link(object, 1, 0);
    }

    /// Makes an object the first child of `destination`.
    pub fn insert_object(&mut self, object: u16, destination: u16) {
        self.remove_object(object);
        if object == 0 || destination == 0 {
            return;
        }
        let first = self.child(destination);
        self.set_link(object, 1, first);
        self.set_link(destination, 2, object);
        self.set_link(object, 0, destination);
    }

    /// Address of an object's property table, which starts with its name.
    fn properties(&self, object: u16) -> usize {
        self.word(self.object(object) + if self.version <= 3 { 7 } else { 12 }) as usize
    }

    /// Address of the packed string that is an object's short name.
    pub fn object_name(&self, object: u16) -> Option<usize> {
        if object == 0 {
            return None;
        }
        let table = self.properties(object);
        (self.byte(table) != 0).then_some(table + 1)
    }

    /// Reads the property whose size byte is at `address`. A number of zero
    /// ends the table.
    fn property_at(&self, address: usize) -> Property {
        let size = self.byte(address);
        if self.version <= 3 {
            Property {
                number: (size & 0x1f) as u16,
                length: (size >> 5) as usize + 1,
                data: address + 1,
            }
        } else if size & 0x80 != 0 {
            // A second size byte holds the length, where zero means 64.
            let length = (self.byte(address + 1) & 0x3f) as usize;
            Property {
                number: (size & 0x3f) as u16,
                length: if length == 0 { 64 } else { length },
                data: address + 2,
            }
        } else {
            Property {
                number: (size & 0x3f) as u16,
                length: if size & 0x40 != 0 { 2 } else { 1 },
                data: address + 1,
            }
        }
    }

    fn first_property(&self, object: u16) -> Property {
        let table = self.properties(object);
        self.property_at(table + 1 + 2 * self.byte(table) as usize)
    }

    /// Properties are stored in descending order of number.
    fn find_property(&self, object: u16, number: u16) -> Option<Property> {
        if object == 0 {
            return None;
        }
        let mut property = self.first_property(object);
        while property.number > number {
            property = self.property_at(property.data + property.length);
        }
        (property.number == number && number != 0).then_some(property)
    }

    /// `get_prop`: the property's value, or the default for its number.
    pub fn property(&mut self, object: u16, number: u16) -> u16 {
        match self.find_property(object, number) {
            Some(Property {
                length: 1, data, ..
            }) => self.byte(data) as u16,
            Some(Property { data, .. }) => self.word(data),
            None => self.word(self.objects + 2 * (number as usize).saturating_sub(1)),
        }
    }

    /// `get_prop_addr`: the address of the property's data, or zero.
    pub fn property_address(&self, object: u16, number: u16) -> u16 {
        self.find_property(object, number)
            .map_or(0, |property| property.data as u16)
    }

    /// `get_next_prop`: the number of the property after `number`, or of the
    /// first one when `number` is zero.
    pub fn next_property(&mut self, object: u16, number: u16) -> u16 {
        if object == 0 {
            0
        } else if number == 0 {
            self.first_property(object).number
        } else {
            match self.find_property(object, number) {
                Some(property) => self.property_at(property.data + property.length).number,
                None => {
                    self.fault(format!(
                        "object {object} has no property {number} to follow"
                    ));
                    0
                }
            }
        }
    }

    /// `put_prop`.
    pub fn set_property(&mut self, object: u16, number: u16, value: u16) {
        match self.find_property(object, number) {
            Some(Property {
                length: 1, data, ..
            }) => self.set_byte(data, value as u8),
            Some(Property { data, .. }) => self.set_word(data, value),
            None => self.fault(format!("object {object} has no property {number} to set")),
        }
    }

    /// `get_prop_len`: the length of the property whose data is at `address`.
    pub fn property_length(&self, address: u16) -> u16 {
        if address == 0 {
            return 0;
        }
        let size = self.byte(address as usize - 1);
        if self.version <= 3 {
            (size >> 5) as u16 + 1
        } else if size & 0x80 != 0 {
            if size & 0x3f == 0 {
                64
            } else {
                (size & 0x3f) as u16
            }
        } else if size & 0x40 != 0 {
            2
        } else {
            1
        }
    }
}
