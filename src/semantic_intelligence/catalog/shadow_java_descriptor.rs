fn descriptor_field(input: &str) -> Option<&str> {
    let field = input.trim_start_matches('[');
    let tail = field.get(1..)?;
    match field.as_bytes()[0] {
        b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' => Some(tail),
        b'L' => {
            let (name, remaining) = tail.split_once(';')?;
            (!name.contains(['.', '[', '(', ')']) && name.split('/').all(|part| !part.is_empty()))
                .then_some(remaining)
        }
        _ => None,
    }
}

pub(super) fn field_descriptor_valid(descriptor: &str) -> bool {
    descriptor_field(descriptor) == Some("")
}

fn descriptor_parameter_matches(mut field: &str, mut erased: &str) -> bool {
    while let Some(element) = field.strip_prefix('[') {
        let Some(erased_element) = erased.strip_suffix("[]") else {
            return false;
        };
        field = element;
        erased = erased_element;
    }
    match field {
        "B" => erased == "byte",
        "C" => erased == "char",
        "D" => erased == "double",
        "F" => erased == "float",
        "I" => erased == "int",
        "J" => erased == "long",
        "S" => erased == "short",
        "Z" => erased == "boolean",
        _ => field
            .strip_prefix('L')
            .and_then(|name| name.strip_suffix(';'))
            .is_some_and(|binary| {
                binary.len() == erased.len()
                    && binary.bytes().zip(erased.bytes()).all(|(left, right)| {
                        left == right || (matches!(left, b'/' | b'$') && right == b'.')
                    })
            }),
    }
}

pub(super) fn descriptor_valid(descriptor: &str, erased_parameters: &[String]) -> bool {
    let Some((mut parameters, result)) = descriptor
        .strip_prefix('(')
        .and_then(|text| text.split_once(')'))
    else {
        return false;
    };
    for erased in erased_parameters {
        let Some(remaining) = descriptor_field(parameters) else {
            return false;
        };
        if !descriptor_parameter_matches(&parameters[..parameters.len() - remaining.len()], erased)
        {
            return false;
        }
        parameters = remaining;
    }
    parameters.is_empty() && (result == "V" || descriptor_field(result) == Some(""))
}
