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

/// Match a parser-owned display head and array rank to an independently
/// attributed compiler descriptor. Generic arguments are written evidence.
#[cfg(feature = "spring_boot")]
pub(crate) fn field_display_matches(descriptor: &str, head: &str, rank: usize) -> bool {
    let element = descriptor.trim_start_matches('[');
    if descriptor.len() - element.len() != rank {
        return false;
    }
    if descriptor_field(element) != Some("") {
        return false;
    }
    if let Some(binary) = element.strip_prefix('L').and_then(|name| name.strip_suffix(';')) {
        if binary.rsplit('/').next() == Some(head) {
            return true;
        }
        let Some(start) = binary.len().checked_sub(head.len()) else { return false };
        let binary = binary.as_bytes();
        return (start == 0 || matches!(binary[start - 1], b'/' | b'$'))
            && binary[start..].iter().copied().zip(head.bytes()).all(|(actual, written)| {
                let actual = if matches!(actual, b'/' | b'$') { b'.' } else { actual };
                actual == written
            });
    }
    descriptor_parameter_matches(element, head)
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
