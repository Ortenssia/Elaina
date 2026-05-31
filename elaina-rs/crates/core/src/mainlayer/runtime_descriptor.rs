use crate::interface::{DescriptorObject, ObjectMetadata, ObjectType};

pub fn runtime_descriptor() -> DescriptorObject {
    DescriptorObject::new(ObjectMetadata::new(
        "runtime.elaina",
        ObjectType::Runtime,
        "Elaina Runtime",
    ))
}
