
    ; Namespace scopes are captured structurally so semantic resolution never
    ; reconstructs lexical ownership from strings.
    (namespace_declaration) @csharp.namespace_root
    (file_scoped_namespace_declaration) @csharp.namespace_root
    (namespace_declaration name: (_) @csharp.namespace_name)
    (file_scoped_namespace_declaration name: (_) @csharp.namespace_name)
    ; Declaration identifiers are the single C# canonical/builtin name authority.
    (class_declaration name: (identifier) @csharp.class_name)
    (interface_declaration name: (identifier) @csharp.interface_name)
    (struct_declaration name: (identifier) @csharp.struct_name)
    (enum_declaration name: (identifier) @csharp.enum_name)
    (record_declaration name: (identifier) @csharp.record_name)
    (type_parameter_list) @csharp.type_parameters
    ; Neutral direct property type and declaration ownership.
    (class_declaration body: (declaration_list
        (property_declaration
            type: (_) @csharp.property_type
            name: (identifier) @csharp.property_name) @csharp.property_site)) @csharp.property_owner
    (class_declaration body: (declaration_list
        (field_declaration
            . (attribute_list)
            (variable_declaration
                (variable_declarator name: (identifier) @csharp.field_member_name)))
            @csharp.field_declaration_site))
        @csharp.field_member_owner
    (field_declaration (attribute_list
        (attribute) @csharp.field_attribute_site))
        @csharp.field_declaration_site
    (property_declaration type: (generic_name
        (type_argument_list (type) @csharp.property_type_argument))) @csharp.property_argument_owner
    (property_declaration type: (qualified_name name: (generic_name
        (type_argument_list (type) @csharp.property_type_argument)))) @csharp.property_argument_owner
    (property_declaration type: (alias_qualified_name name: (generic_name
        (type_argument_list (type) @csharp.property_type_argument)))) @csharp.property_argument_owner
    ; Direct declaration ownership is retained through the query match identity.
    (class_declaration
        (type_parameter_list
            (type_parameter name: (identifier) @csharp.class_type_parameter))) @csharp.generic_class
    (struct_declaration (type_parameter_list
        (type_parameter name: (identifier) @csharp.property_scope_parameter))) @csharp.property_scope_owner
    (record_declaration (type_parameter_list
        (type_parameter name: (identifier) @csharp.property_scope_parameter))) @csharp.property_scope_owner
    (interface_declaration (type_parameter_list
        (type_parameter name: (identifier) @csharp.property_scope_parameter))) @csharp.property_scope_owner
    ; Class/struct/interface base lists expose entries through the type supertype.
    (base_list (type) @csharp.base_type)
    ; record_base is aliased to base_list. Capture each direct named child
    ; without guessing which concrete _name form the grammar selected.
    (record_declaration
        (base_list
            (_) @csharp.record_base_candidate))
    ; A positional record may invoke its record base constructor. Capture only
    ; the typed name field. Projection suppresses the enclosing candidate by
    ; span, so constructor arguments never enter the written type.
    (record_declaration
        (base_list
            (primary_constructor_base_type
                type: (_) @csharp.base_type)))
    ; Capture the written name and its owning occurrence without framework meaning.
    (attribute name: (_) @csharp.attribute_name) @csharp.attribute_name_owner
    ; Declaration attributes are captured separately so resolution can attach
    ; them to their owning class without confusing method/property attributes.
    (class_declaration
        (attribute_list
            (attribute) @csharp.class_attribute)) @csharp.class_attribute_owner
    (class_declaration (attribute_list
        (attribute name: (generic_name
            (type_argument_list . (type) @csharp.attribute_type_operand .)))
                @csharp.attribute_type_operand_owner))
    (class_declaration (attribute_list
        (attribute name: (identifier)
            (attribute_argument_list
                . (attribute_argument
                    . (typeof_expression type: (_) @csharp.attribute_type_operand) .)
                .)) @csharp.attribute_type_operand_owner))
    ; Method attributes retain their declaration owner so framework consumers
    ; can authorize action semantics without scanning written class text.
    (method_declaration
        (attribute_list
            (attribute) @csharp.method_attribute)) @csharp.method_attribute_owner
    (property_declaration
        (attribute_list
            (attribute) @csharp.property_attribute)) @csharp.property_attribute_owner
    ; A name with no following argument list.
    (attribute name: (_) .) @csharp.attribute_without_arguments
    ((attribute (attribute_argument_list) @_attribute_arguments) @csharp.attribute_without_arguments
        (#match? @_attribute_arguments "^[(]([[:space:]]|/[*][^*]*[*]+([^/*][^*]*[*]+)*/|//[^\\r\\n]*[\\r\\n])*[)]$"))
    ; A sole positional regular string literal. Named, compound, escaped,
    ; encoded and interpolated forms remain outside this exact receipt.
    (attribute
        (attribute_argument_list
            . (attribute_argument
                . (string_literal . (string_literal_content) @csharp.attribute_string .) .)
            .)) @csharp.attribute_string_owner
    ((attribute
        (attribute_argument_list
            . (attribute_argument . (string_literal) @csharp.attribute_string_empty .)
            .)) @csharp.attribute_string_owner
        (#eq? @csharp.attribute_string_empty "\"\""))
    (attribute (attribute_argument_list
        (attribute_argument
            name: (identifier) @csharp.attribute_member_name
            "="
            (_) @csharp.attribute_member_value))) @csharp.attribute_member_owner
    (attribute (attribute_argument_list
        (attribute_argument
            name: (identifier)
            "="
            (string_literal . (string_literal_content) @csharp.attribute_member_string .)
                @csharp.attribute_member_string_owner)))
    ((attribute (attribute_argument_list
        (attribute_argument
            name: (identifier)
            "="
            (string_literal) @csharp.attribute_member_string_empty)))
        (#eq? @csharp.attribute_member_string_empty "\"\""))
    (attribute_list
        (attribute_target_specifier)
        (attribute) @csharp.attribute_explicit_target)
    (attribute_list
        (attribute_target_specifier "method")
        (attribute) @csharp.attribute_method_target)
    (attribute_list
        (attribute_target_specifier "type")
        (attribute) @csharp.attribute_type_target)
    (attribute_list
        (attribute_target_specifier "property")
        (attribute) @csharp.attribute_property_target)
    (attribute_list
        (attribute_target_specifier "field")
        (attribute) @csharp.attribute_field_target)
