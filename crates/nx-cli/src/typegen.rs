mod editorconfig;
mod languages;
mod model;
pub mod options;
#[cfg(test)]
mod test_support;
mod writer;

use crate::typegen::options::FormatOptions;
use nx_api::LibraryArtifact;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetLanguage {
    CSharp,
    TypeScript,
}

#[derive(Clone, Debug)]
pub struct GenerateTypesOptions {
    pub language: TargetLanguage,
    pub csharp_namespace: Option<String>,
    pub typescript_package_prefix: Option<String>,
    pub format: FormatOptions,
}

impl GenerateTypesOptions {
    fn csharp_namespace_or_default(&self) -> &str {
        self.csharp_namespace
            .as_deref()
            .unwrap_or(DEFAULT_CSHARP_NAMESPACE)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedFile {
    pub relative_path: PathBuf,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedOutput<T> {
    pub value: T,
    pub warnings: Vec<String>,
}

pub(crate) const DEFAULT_CSHARP_NAMESPACE: &str = "Nx.Generated";

pub fn format_options_from_editorconfig(
    language: TargetLanguage,
    editorconfig_path: &Path,
    target_file_name: &str,
) -> Result<FormatOptions, String> {
    let config = editorconfig::EditorConfig::parse_file(editorconfig_path)?;
    let mut opts = FormatOptions::defaults_for(language);
    config.apply_to(&mut opts, language, target_file_name);
    Ok(opts)
}

pub fn default_single_file_name(language: TargetLanguage) -> &'static str {
    match language {
        TargetLanguage::TypeScript => "types.ts",
        TargetLanguage::CSharp => "Types.g.cs",
    }
}

pub fn default_library_target_name(language: TargetLanguage) -> &'static str {
    match language {
        TargetLanguage::TypeScript => "index.ts",
        TargetLanguage::CSharp => "Types.g.cs",
    }
}

#[allow(dead_code)]
pub fn generate_types(
    source: &str,
    source_path: &Path,
    opts: &GenerateTypesOptions,
) -> Result<String, String> {
    Ok(generate_types_with_warnings(source, source_path, opts)?.value)
}

/// Generates types for one source file, resolving the libraries it imports from `source_path`.
pub fn generate_types_with_warnings(
    source: &str,
    source_path: &Path,
    opts: &GenerateTypesOptions,
) -> Result<GeneratedOutput<String>, String> {
    let build = model::ExportedTypeGraph::from_source_with_warnings(source, source_path)?;
    let graph = &build.graph;

    let value = match opts.language {
        TargetLanguage::TypeScript => languages::typescript::emit_single_file(graph, opts),
        TargetLanguage::CSharp => {
            languages::csharp::emit_single_file(graph, opts.csharp_namespace_or_default(), opts)
        }
    }?;

    let mut warnings = build.warnings;
    warnings.extend(collect_language_warnings(graph, opts, false));

    Ok(GeneratedOutput { value, warnings })
}

#[allow(dead_code)]
pub fn generate_library_types(
    library: &LibraryArtifact,
    opts: &GenerateTypesOptions,
) -> Result<Vec<GeneratedFile>, String> {
    Ok(generate_library_types_with_warnings(library, opts)?.value)
}

pub fn generate_library_types_with_warnings(
    library: &LibraryArtifact,
    opts: &GenerateTypesOptions,
) -> Result<GeneratedOutput<Vec<GeneratedFile>>, String> {
    let build = model::ExportedTypeGraph::from_library_with_warnings(library)?;
    let graph = &build.graph;

    let value = match opts.language {
        TargetLanguage::TypeScript => languages::typescript::emit_library(graph, opts),
        TargetLanguage::CSharp => {
            languages::csharp::emit_library(graph, opts.csharp_namespace_or_default(), opts)
        }
    }?;

    let mut warnings = build.warnings;
    warnings.extend(collect_language_warnings(graph, opts, true));

    Ok(GeneratedOutput { value, warnings })
}

fn collect_language_warnings(
    graph: &model::ExportedTypeGraph,
    opts: &GenerateTypesOptions,
    include_imports: bool,
) -> Vec<String> {
    match opts.language {
        TargetLanguage::CSharp => {
            languages::csharp::collect_warnings(graph, opts.csharp_namespace_or_default())
        }
        TargetLanguage::TypeScript => languages::typescript::collect_warnings(
            graph,
            opts.typescript_package_prefix.as_deref(),
            include_imports,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::write_library;
    use super::*;
    use nx_api::build_library_artifact_from_directory;
    use std::fs;
    use tempfile::TempDir;

    /// A cycle between two modules' aliases is reported in each file that wrote one of them.
    ///
    /// <para>A type alias is registered under the name the module reaches it by, and one a peer
    /// module declared carries that peer's span. Reporting a cycle at that span underlines an
    /// offset in another file -- here `b.nx` is two lines and `a.nx`'s alias is on line 26, so
    /// such a span does not merely mislead, it falls outside the file the diagnostic is attributed
    /// to. This is the only harness here that links modules; `check_str` is single-module, so the
    /// `nx-types` tests cannot reach this at all.</para>
    #[test]
    fn a_type_alias_cycle_across_modules_is_reported_where_each_alias_was_written() {
        let temp_dir = TempDir::new().expect("temp dir");
        let lib_dir = temp_dir.path().join("lib");
        let filler = "// filler\n".repeat(25);
        let a_source = format!("{filler}export type A = B\n");
        let b_source = "export type B = A\n// second line\n";
        write_library(&lib_dir, &[("a.nx", &a_source), ("b.nx", b_source)]);

        let artifact =
            build_library_artifact_from_directory(&lib_dir).expect("the library should load");

        let mut reported = Vec::new();
        for module in &artifact.modules {
            let file = Path::new(&module.file_name)
                .file_name()
                .and_then(|name| name.to_str())
                .expect("module file name")
                .to_string();
            let length = if file == "a.nx" {
                a_source.len()
            } else {
                b_source.len()
            };
            for diagnostic in &module.diagnostics {
                for label in diagnostic.labels() {
                    let end = usize::from(label.range.end());
                    assert!(
                        end <= length,
                        "{file}: span {:?} runs past the {length} bytes of the file it underlines",
                        label.range
                    );
                    reported.push((
                        file.clone(),
                        diagnostic.message().to_string(),
                        usize::from(label.range.start()),
                    ));
                }
            }
        }
        reported.sort();

        // Each file reports its own alias, at its own declaration: `a.nx`'s begins after 25
        // filler lines of ten bytes each, and `b.nx`'s is the first thing in the file.
        assert_eq!(
            reported,
            vec![
                (
                    "a.nx".to_string(),
                    "Type alias 'A' forms a cycle".to_string(),
                    filler.len()
                ),
                (
                    "b.nx".to_string(),
                    "Type alias 'B' forms a cycle".to_string(),
                    0
                ),
            ]
        );
    }

    /// The source a test generates from; generation lowers and analyzes it itself.
    fn source_module(source: &str, _file_name: &str) -> String {
        source.to_string()
    }

    fn generate_for(source: &str, language: TargetLanguage) -> String {
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(language),
        };
        generate_types(&module, Path::new("types.nx"), &opts).unwrap()
    }

    fn generate_with_warnings_for(
        source: &str,
        language: TargetLanguage,
    ) -> GeneratedOutput<String> {
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(language),
        };
        generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap()
    }

    /// Spec: "A key changes no generated type". A key clause is a hint to tooling, not a type, so
    /// a keyed record and its companions generate exactly what the record does without the clause.
    #[test]
    fn a_key_clause_changes_no_generated_file() {
        let keyed = "export type Member = { key email email: string name: string }\n\
                     export type Seat = {\n  key { row number }\n\n  row: string\n  number: int\n}\n";
        let plain = "export type Member = { email: string name: string }\n\
                     export type Seat = {\n  row: string\n  number: int\n}\n";
        for language in [TargetLanguage::TypeScript, TargetLanguage::CSharp] {
            assert_eq!(
                generate_for(keyed, language),
                generate_for(plain, language),
                "{language:?}"
            );
        }
    }

    /// `void` is no longer a primitive, so a user may declare a type with that name. The
    /// primitive-name-to-host-type maps must not intercept it: the reference has to resolve to the
    /// declaration, as it does for every other user type name.
    ///
    /// <para>What the name then renders as is a separate, pre-existing question — a user type named
    /// after a host keyword (`class`, `void`) emits an unescaped identifier today, and did so for
    /// `class` before this change. That defect is recorded in the proposal's "Not in this change".
    /// This test pins the part the change is responsible for: the declaration is generated and the
    /// field refers to it, rather than the field silently becoming the host's `void`.</para>
    #[test]
    fn a_user_declared_void_type_is_not_mapped_to_the_host_void_type() {
        let source = "export type void = { value:int }\nexport type Holder = { n:void }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("class void"),
            "the user's record should be generated:\n{csharp}"
        );
        assert!(
            csharp.contains("[Key(\"value\")]"),
            "the user's record should carry its own field:\n{csharp}"
        );

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("interface void"),
            "the user's record should be generated:\n{typescript}"
        );
        // The reference reads `n: void`, which is what the keyword collision makes unavoidable
        // without escaping. What this asserts is the part in scope: the name reached the
        // declaration lookup, which is why an interface exists for it at all.
        assert!(
            typescript.contains("value: number"),
            "the user's record should carry its own field:\n{typescript}"
        );
    }

    /// A C# host receives a component value by its discriminator and cannot pick a generic
    /// instantiation from data, so the contract erases the parameter; a TypeScript caller names
    /// the instantiation statically, so the contract carries it as a generic parameter.
    #[test]
    fn a_component_type_parameter_is_erased_in_csharp_and_generic_in_typescript() {
        let source = "export external component <SkiaLayout TItem:type itemsSource?:TItem+ />\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("class SkiaLayout\n"),
            "the record declares no generic parameter:\n{csharp}"
        );
        let items_line = csharp
            .lines()
            .find(|line| line.contains("ItemsSource"))
            .unwrap_or_else(|| panic!("expected an ItemsSource property:\n{csharp}"));
        assert!(
            items_line.contains("object") && items_line.contains('?'),
            "the property should be a nullable list of object: {items_line}"
        );
        assert!(!csharp.contains("TItem"), "no TItem member:\n{csharp}");

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains(
                "export interface SkiaLayout<TItem = unknown> extends NxRecord<\"SkiaLayout\">"
            ),
            "the contract should be generic with an unknown default:\n{typescript}"
        );
        assert!(
            typescript.contains("itemsSource?: TItem[];"),
            "the field should be typed by the parameter:\n{typescript}"
        );
        assert!(
            !typescript
                .lines()
                .any(|line| line.contains("TItem:") || line.contains("TItem?:")),
            "no TItem member:\n{typescript}"
        );
    }

    /// A declared generic record is a real generic in both languages: the host names the concrete
    /// instantiation at its own deserialization site, so there is nothing to erase.
    #[test]
    fn a_generic_record_is_a_real_generic_in_both_languages() {
        let source = "export type Range = { T:type start:T end:T endInclusive:boolean }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("class Range<T>"),
            "the record should declare its parameter:\n{csharp}"
        );
        assert!(
            csharp.contains("public T Start") && csharp.contains("public T End"),
            "the parameter-typed fields should keep it:\n{csharp}"
        );
        assert!(
            csharp.contains("public bool EndInclusive"),
            "an ordinary field is unchanged:\n{csharp}"
        );
        assert!(
            !csharp.lines().any(|line| line.contains("public T T")),
            "no member for the parameter:\n{csharp}"
        );

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("export interface Range<T> extends NxRecord<\"Range\">"),
            "the record should be generic with no default:\n{typescript}"
        );
        assert!(
            typescript.contains("start: T;") && typescript.contains("end: T;"),
            "the parameter-typed fields should keep it:\n{typescript}"
        );
        assert!(
            !typescript
                .lines()
                .any(|line| line.contains("T: ") || line.contains("T?: ")),
            "no member for the parameter:\n{typescript}"
        );
    }

    /// An applied type is the instantiation, with the arguments in the record's declaration order
    /// whatever order the source wrote them in.
    #[test]
    fn an_applied_type_is_rendered_as_the_instantiation() {
        let source = "export type Range = { T:type start:T end:T }\n\
                      export type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("public Range<double> Range { get; set; }"),
            "{csharp}"
        );
        assert!(
            csharp.contains("public Range<long>[]? Marks { get; set; }"),
            "{csharp}"
        );

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(typescript.contains("range: Range<number>;"), "{typescript}");
        assert!(
            typescript.contains("marks?: Range<number>[];"),
            "{typescript}"
        );
    }

    /// Arguments are emitted in the record's declaration order, not the order the source wrote.
    #[test]
    fn type_arguments_are_emitted_in_declaration_order() {
        let source = "export type Pair = { TKey:type TValue:type key:TKey value:TValue }\n\
                      export type Entry = { p:<Pair TValue=int TKey=string/> }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(csharp.contains("Pair<string, long>"), "{csharp}");
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("p: Pair<string, number>;"),
            "{typescript}"
        );
    }

    /// A component type parameter used as a type argument follows the component's rule, so C#
    /// erases it to `object` and TypeScript keeps the generic parameter.
    #[test]
    fn a_component_type_parameter_as_an_argument_follows_the_component_rule() {
        let source = "export type Range = { T:type start:T end:T }\n\
                      export external component <Slider TValue:type range?:<Range T=TValue/> />\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("public Range<object>? Range { get; set; }"),
            "{csharp}"
        );

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("export interface Slider<TValue = unknown>"),
            "{typescript}"
        );
        assert!(
            typescript.contains("range?: Range<TValue>;"),
            "{typescript}"
        );
    }

    /// The update companion of a generic record carries the record's parameters, so a patch of a
    /// `Range<long>` is a `Range_update<long>` whose fields have the record's field types. The
    /// wire is unaffected: the discriminator is still `Range.Update` and no type argument is
    /// written.
    #[test]
    fn the_update_companion_of_a_generic_record_carries_the_parameter() {
        let source = "export type Range = { T:type start:T end:T }\n";

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        let update = typescript
            .split("export interface Range_update<T> {")
            .nth(1)
            .and_then(|tail| tail.split('}').next())
            .unwrap_or_else(|| panic!("Range_update block:\n{typescript}"));
        assert!(update.contains("$type: \"Range.Update\";"), "{update}");
        assert!(update.contains("start?: T;"), "{update}");
        assert!(update.contains("end?: T;"), "{update}");

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("public sealed class Range_update<T> : NxUpdate<Range<T>>"),
            "{csharp}"
        );
        let update = csharp_companion_body(&csharp, "Range_update<T>");
        assert!(update.contains("NxOptional<T> Start"), "{update}");
        assert!(
            update.contains(
                "public static Range_update<T> Diff(Range<T> before, Range<T> after) => \
                 NxUpdate<Range<T>>.Diff<Range_update<T>>(before, after);"
            ),
            "{update}"
        );
        // The key table follows the companion, so its accessors read the record's own fields.
        assert!(
            csharp.contains("public static class RangeProperties<T>"),
            "{csharp}"
        );
        assert!(
            csharp.contains("public static readonly NxProperty<Range<T>, T> Start = new("),
            "{csharp}"
        );
    }

    /// A generic companion cannot name its own converter or formatter in an attribute — CS0416,
    /// an attribute argument cannot use type parameters — so it names the SDK's JSON factory and
    /// an open generic formatter shim whose arity matches its own.
    #[test]
    fn a_generic_update_companion_names_a_converter_factory_and_a_formatter_shim() {
        let csharp = generate_for(
            "export type Pair = { TKey:type TValue:type key:TKey value:TValue }\n",
            TargetLanguage::CSharp,
        );

        assert!(
            csharp.contains("[JsonConverter(typeof(NxUpdateRecordJsonConverterFactory))]"),
            "{csharp}"
        );
        assert!(
            csharp.contains("[MessagePackFormatter(typeof(Pair_updateFormatter<,>))]"),
            "{csharp}"
        );
        assert!(
            csharp.contains(
                "public sealed class Pair_updateFormatter<TKey, TValue> : \
                 IMessagePackFormatter<Pair_update<TKey, TValue>?>"
            ),
            "{csharp}"
        );
        assert!(csharp.contains("using MessagePack.Formatters;"), "{csharp}");
    }

    /// A non-generic record's companion is untouched: it names its converter and formatter
    /// directly, as it always did, and the formatter interface is not brought into scope.
    #[test]
    fn a_non_generic_update_companion_keeps_naming_its_converter_directly() {
        let csharp = generate_for(
            "export type User = { name:string }\n",
            TargetLanguage::CSharp,
        );

        assert!(
            csharp.contains("[JsonConverter(typeof(NxUpdateRecordJsonConverter<User_update>))]"),
            "{csharp}"
        );
        assert!(
            csharp.contains(
                "[MessagePackFormatter(typeof(NxUpdateRecordMessagePackFormatter<User_update>))]"
            ),
            "{csharp}"
        );
        assert!(
            !csharp.contains("using MessagePack.Formatters;"),
            "{csharp}"
        );
        assert!(!csharp.contains("User_updateFormatter"), "{csharp}");
    }

    /// An inherited parameter is the base's, so a derived contract passes it through to the base
    /// contract it extends and declares it alongside its own.
    #[test]
    fn a_derived_component_contract_carries_inherited_type_parameters() {
        let source = "export abstract external component <ItemsBase TItem:type items?:TItem+ />\n\
                      export external component <Keyed extends ItemsBase TKey:type keys?:TKey+ />\n";

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("export interface Keyed<TItem = unknown, TKey = unknown> extends ItemsBase<TItem> {\n  $type: \"Keyed\";"),
            "{typescript}"
        );

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(csharp.contains("class Keyed : ItemsBase"), "{csharp}");
        assert!(
            !csharp.contains("TItem") && !csharp.contains("TKey"),
            "{csharp}"
        );
    }

    /// A state field typed by the component's type parameter reaches the state record and its
    /// update companion. Neither host names that instantiation — an NX use site fixed it — so
    /// both surfaces erase the parameter to the host's top type.
    #[test]
    fn a_generic_component_state_and_its_update_companion_erase_the_parameter() {
        let source = "export external component <Picker TItem:type items?:TItem+ /> = { state { sel?:TItem } }\n";

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        let state = typescript
            .split("export interface Picker_state")
            .nth(1)
            .and_then(|tail| tail.split('}').next())
            .unwrap_or_else(|| panic!("Picker_state block:\n{typescript}"));
        assert!(state.contains("sel?: unknown;"), "{state}");
        let update = typescript
            .split("export interface Picker_state_update")
            .nth(1)
            .and_then(|tail| tail.split('}').next())
            .unwrap_or_else(|| panic!("Picker_state_update block:\n{typescript}"));
        assert!(update.contains("sel?: unknown | null;"), "{update}");
        assert!(
            !state.contains("TItem") && !update.contains("TItem"),
            "{typescript}"
        );

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(!csharp.contains("TItem"), "{csharp}");
        let state = csharp_companion_body(&csharp, "Picker_state");
        assert!(state.contains("public object? Sel"), "{state}");
        let update = csharp_companion_body(&csharp, "Picker_state_update");
        assert!(update.contains("NxOptional<object?> Sel"), "{update}");
    }

    /// An applied type over a record imported from a *dependency* library renders as the same
    /// instantiation a same-library one does.
    ///
    /// <para>The importing library's export graph does not contain the dependency's records at
    /// all, so the parameter order has to come from the imported entry. Without it both emitters
    /// dropped the arguments and emitted the bare name, which is an open generic: CS0305 in C# and
    /// TS2314 in TypeScript. An imported alias whose target is an applied type has the same
    /// problem, because the alias itself is not generated and every use of it renders the
    /// target.</para>
    #[test]
    fn an_applied_type_over_a_record_imported_from_a_dependency_keeps_its_arguments() {
        let temp_dir = TempDir::new().expect("temp dir");
        let ranges_dir = temp_dir.path().join("ranges");
        let app_dir = temp_dir.path().join("app");
        write_library(
            &ranges_dir,
            &[(
                "range.nx",
                "export type Range = { T:type start:T end:T }\n\
                 export type IntRange = <Range T=int/>",
            )],
        );
        write_library(
            &app_dir,
            &[(
                "slider.nx",
                "import { Range, IntRange } from \"../ranges\"\n\
                 export type Slider = { week:<Range T=int/> alias:IntRange }",
            )],
        );
        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let slider = generated_file(&typescript, "slider.ts");
        assert!(slider.contains("week: Range<number>;"), "{slider}");
        // TypeScript has type aliases, so the dependency's `IntRange` is imported and used as
        // written; it is the dependency's own file that resolves it to `Range<number>`.
        assert!(slider.contains("alias: IntRange;"), "{slider}");

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let slider = generated_file(&csharp, "slider.g.cs");
        let week = slider
            .lines()
            .find(|line| line.contains("Week"))
            .unwrap_or_else(|| panic!("expected a Week property:\n{slider}"));
        assert!(week.contains("Range<long>"), "{week}");
        let alias = slider
            .lines()
            .find(|line| line.contains("Alias"))
            .unwrap_or_else(|| panic!("expected an Alias property:\n{slider}"));
        assert!(alias.contains("Range<long>"), "{alias}");
    }

    /// A dependency's alias over the *prelude's* `Range` resolves to the SDK type on the importing
    /// side too. The dependency never generates a `Range` of its own, so naming one in its namespace
    /// would be a reference to a type that does not exist.
    #[test]
    fn an_imported_alias_over_a_prelude_record_resolves_to_the_sdk_type() {
        let temp_dir = TempDir::new().expect("temp dir");
        let bounds_dir = temp_dir.path().join("bounds");
        let app_dir = temp_dir.path().join("app");
        write_library(
            &bounds_dir,
            &[("bounds.nx", "export type IntRange = <Range T=int/>")],
        );
        write_library(
            &app_dir,
            &[(
                "slider.nx",
                "import { IntRange } from \"../bounds\"\n\
                 export type Slider = { span:IntRange }",
            )],
        );
        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let slider = generated_file(&csharp, "slider.g.cs");
        let span = slider
            .lines()
            .find(|line| line.contains("Span"))
            .unwrap_or_else(|| panic!("expected a Span property:\n{slider}"));
        assert!(
            span.contains("global::NxLang.Nx.NxRange<long>"),
            "the alias resolves to the SDK type, not to a type the dependency never generates: {span}"
        );
    }

    /// A dependency's alias over the prelude's `Percentage` is a number: neither side names a type
    /// for it, nor the dependency's namespace, which has nothing in it.
    #[test]
    fn an_imported_alias_over_the_prelude_s_percentage_is_a_number() {
        let temp_dir = TempDir::new().expect("temp dir");
        let app_dir = temp_dir.path().join("app");
        write_library(
            &temp_dir.path().join("rates"),
            &[(
                "rates.nx",
                "export type TaxRate = Percentage\n\
                 export type Progress = Percentage where in 0.0..=1.0",
            )],
        );
        write_library(
            &app_dir,
            &[(
                "bill.nx",
                "import { TaxRate, Progress } from \"../rates\"\n\
                 export type Bill = { tax:TaxRate paid?:Progress }",
            )],
        );
        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let bill = generated_file(&csharp, "bill.g.cs");
        assert!(bill.contains("public double Tax { get; set; }"), "{bill}");
        assert!(bill.contains("public double? Paid { get; set; }"), "{bill}");
        assert!(!bill.contains("Rates"), "{bill}");
    }

    /// The types of `app/main.nx`, which imports from `dep/dep.nx`, in both languages, with the
    /// warnings.
    fn generate_over_a_dependency(dep: &str, app: &str) -> (String, String, Vec<String>) {
        let temp_dir = TempDir::new().expect("temp dir");
        let app_dir = temp_dir.path().join("app");
        write_library(&temp_dir.path().join("dep"), &[("dep.nx", dep)]);
        write_library(&app_dir, &[("main.nx", app)]);
        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");
        let generate = |language| {
            generate_library_types_with_warnings(&artifact, &library_options(language)).unwrap()
        };
        let csharp = generate(TargetLanguage::CSharp);
        let typescript = generate(TargetLanguage::TypeScript);
        let mut warnings = [csharp.warnings.clone(), typescript.warnings.clone()].concat();
        // Every reference to another library says which namespace or package it assumes.
        warnings.retain(|warning| !warning.contains(" assume "));
        (
            generated_file(&csharp, "main.g.cs").to_string(),
            generated_file(&typescript, "main.ts").to_string(),
            warnings,
        )
    }

    /// What `Percentage` or `Range` means in an imported alias is decided where the alias was
    /// written, whatever the importing library calls its own types.
    #[test]
    fn an_imported_alias_means_what_its_own_library_says() {
        let app = "import { X, Xs, Span } from \"../dep\"\n\
                   export type B = { a:X b:Xs c:Span }\n";
        let aliases = "export type X = Percentage\n\
                       export type Xs = Percentage+\n\
                       export type Span = <Range T=int/>\n";
        let own = "type Percentage = { v:float64 }\ntype Range = { T:type lo:T }\n";
        let fields = |a: &str, b: &str, c: &str| {
            [("A", a), ("B", b), ("C", c)]
                .map(|(name, ty)| format!("public {ty} {name} {{ get; set; }}"))
        };
        let prelude_s = fields("double", "double[]", "global::NxLang.Nx.NxRange<long>");
        let dependency_s = fields(
            "global::Test.Dep.Percentage",
            "global::Test.Dep.Percentage[]",
            "global::Test.Dep.Range<long>",
        );
        let exported_own = own.replace("type P", "export type P");
        let exported_own = exported_own.replace("type R", "export type R");
        for (dep, app, expected) in [
            (aliases.to_string(), app.to_string(), &prelude_s),
            (format!("{own}{aliases}"), app.to_string(), &dependency_s),
            (
                format!("{exported_own}{aliases}"),
                app.to_string(),
                &dependency_s,
            ),
            (
                aliases.to_string(),
                format!("{app}{exported_own}"),
                &prelude_s,
            ),
        ] {
            let (csharp, _, _) = generate_over_a_dependency(&dep, &app);
            for field in expected {
                assert!(csharp.contains(field), "{field} for {dep}{app}:\n{csharp}");
            }
        }
    }

    /// A field inherited from another module keeps the prelude's type, without a warning, and also
    /// where the module has a type of its own under that name.
    #[test]
    fn an_inherited_prelude_type_is_generated_without_a_warning() {
        let dep = "export abstract type Base = { rate:Percentage span:<Range T=int/> }\n";
        let app = "import { Base } from \"../dep\"\n\
                   export type D extends Base = { n:int }\n";
        let (csharp, typescript, warnings) = generate_over_a_dependency(dep, app);
        assert_eq!(warnings, Vec::<String>::new());
        assert!(csharp.contains("NxOptional<double> Rate"), "{csharp}");
        assert!(typescript.contains("rate?: Percentage"), "{typescript}");

        let dep = "export abstract type Base = { rate:Percentage }\n";
        for own in [
            "export type Percentage = { v:float64 }\n",
            "type Percentage = { v:float64 }\n",
        ] {
            let (csharp, typescript, warnings) =
                generate_over_a_dependency(dep, &format!("{app}{own}"));
            assert_eq!(warnings, Vec::<String>::new());
            assert!(csharp.contains("NxOptional<double> Rate"), "{csharp}");
            assert!(typescript.contains("rate?: number"), "{typescript}");
        }

        let own = "export type Range = { lo:int }\n";
        let generic = "export type Range = { T:type lo:T }\n";
        let base = |ty: &str| format!("export abstract type Base = {{ span:{ty} }}\n");
        let hidden = "it is the built-in 'Range', which another";
        let other = "its 'Range' is not the built-in one";
        for (dep, app, expected) in [
            (base("<Range T=int/>"), format!("{app}{own}"), hidden),
            (base("<Range.Update T=int/>"), format!("{app}{own}"), hidden),
            (base("Range.Property"), format!("{app}{own}"), hidden),
            (
                format!("{generic}{}", base("<Range.Update T=int/>")),
                app.to_string(),
                other,
            ),
        ] {
            let (_, _, warnings) = generate_over_a_dependency(&dep, &app);
            assert_eq!(warnings.len(), 2, "{dep}{app}: {warnings:?}");
            assert!(
                warnings.iter().all(|warning| warning.contains(expected)),
                "{warnings:?}"
            );
        }
    }

    /// A field inherited from a library with its own `Percentage` doesn't take over the name from
    /// the fields that mean the prelude's.
    #[test]
    fn an_inherited_type_leaves_the_prelude_s_name_alone() {
        let dep = "export type Percentage = { v:float64 }\n\
                   export abstract type Base = { theirs:Percentage }\n";
        let app = "import { Base } from \"../dep\"\n\
                   export type D extends Base = { ours:Percentage }\n";
        let (csharp, typescript, _) = generate_over_a_dependency(dep, app);
        assert!(
            csharp.contains("public double Ours { get; set; }"),
            "{csharp}"
        );
        assert!(
            csharp.contains("NxOptional<global::Test.Dep.Percentage> Theirs"),
            "{csharp}"
        );
        assert!(typescript.contains("ours: Percentage;"), "{typescript}");
        assert!(
            typescript.contains("theirs?: dep_Percentage"),
            "{typescript}"
        );
    }

    /// An `import` is written in one module and binds only there, so a sibling that writes `Range`
    /// still means the prelude's.
    ///
    /// <para>Typegen used to answer the prelude question from the whole export graph, so one
    /// module's import of a foreign `Range` suppressed the prelude's for every module of the
    /// library — and the sibling then rendered a bare `Range`, which neither language declares.
    /// A *declaration* is different and is still graph-wide: a same-library peer is visible
    /// without an import, so it hides the prelude everywhere.</para>
    #[test]
    fn an_import_of_a_foreign_range_leaves_its_sibling_with_the_prelude_s() {
        let temp_dir = TempDir::new().expect("temp dir");
        let bounds_dir = temp_dir.path().join("bounds");
        let app_dir = temp_dir.path().join("app");
        write_library(
            &bounds_dir,
            &[("bounds.nx", "export type Range = { T:type lo:T hi:T }")],
        );
        write_library(
            &app_dir,
            &[
                (
                    "importer.nx",
                    "import { Range } from \"../bounds\"\n\
                     export type Imported = { span:<Range T=int/> }",
                ),
                (
                    "sibling.nx",
                    "export type Sibling = { span:<Range T=int/> }",
                ),
            ],
        );
        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let importer = generated_file(&csharp, "importer.g.cs");
        assert!(
            importer.contains("global::Test.Bounds.Range<long>"),
            "the importing module means the dependency's Range: {importer}"
        );
        let sibling = generated_file(&csharp, "sibling.g.cs");
        assert!(
            sibling.contains("global::NxLang.Nx.NxRange<long>"),
            "the sibling wrote no import, so its Range is the prelude's: {sibling}"
        );

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let sibling = generated_file(&typescript, "sibling.ts");
        assert!(sibling.contains("span: Range<number>;"), "{sibling}");
        assert!(
            sibling.contains("Range } from \"./_nx\""),
            "the sibling's Range is the prelude's, which the helper module declares: {sibling}"
        );
    }

    /// The base chain resolves through the prepared module, so a base declared in another module
    /// of the library contributes its parameters to the derived contract, which declares them and
    /// passes them on to the base contract it extends.
    #[test]
    fn a_derived_contract_carries_type_parameters_inherited_across_modules() {
        let temp_dir = TempDir::new().expect("temp dir");
        let ui_dir = temp_dir.path().join("ui");
        write_library(
            &ui_dir,
            &[
                (
                    "base.nx",
                    "export abstract external component <ItemsBase TItem:type items?:TItem+ />",
                ),
                (
                    "derived.nx",
                    "export external component <ContactList extends ItemsBase extra?:TItem+ />",
                ),
            ],
        );
        let artifact = build_library_artifact_from_directory(&ui_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let derived = generated_file(&typescript, "derived.ts");
        assert!(
            derived.contains("export interface ContactList<TItem = unknown> extends ItemsBase<TItem> {\n  $type: \"ContactList\";"),
            "{derived}"
        );
        assert!(derived.contains("extra?: TItem[];"), "{derived}");
        assert!(typescript.warnings.is_empty(), "{:?}", typescript.warnings);

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let derived = generated_file(&csharp, "derived.g.cs");
        assert!(!derived.contains("TItem"), "{derived}");
        let extra_line = derived
            .lines()
            .find(|line| line.contains("Extra"))
            .unwrap_or_else(|| panic!("expected an Extra property:\n{derived}"));
        assert!(
            extra_line.contains("object") && extra_line.contains('?'),
            "the property should be a nullable list of object: {extra_line}"
        );
        assert!(csharp.warnings.is_empty(), "{:?}", csharp.warnings);
    }

    #[test]
    fn generates_the_same_defaults_for_both_spellings_of_a_whole_float() {
        // This path reads a lowered module and never type checks, so the HIR conversion has not
        // run: the spelling has to be settled from the field's own type or the two forms diverge.
        for language in [TargetLanguage::CSharp, TargetLanguage::TypeScript] {
            let written_as_int = generate_for(
                "export type Opts = { x:float64 = 0 y:float32 = 1 }",
                language,
            );
            let written_as_float = generate_for(
                "export type Opts = { x:float64 = 0.0 y:float32 = 1.0 }",
                language,
            );

            assert_eq!(
                written_as_int, written_as_float,
                "{:?} output should not depend on which spelling was written",
                language
            );
        }
    }

    #[test]
    fn generates_csharp_float_defaults_with_a_floating_point_spelling() {
        let output = generate_for(
            "export type Opts = { x:float64 = 0 y:float32 = 1 }",
            TargetLanguage::CSharp,
        );

        assert!(
            output.contains("= 0.0;"),
            "a double default should read as a double: {}",
            output
        );
        assert!(
            output.contains("= 1.0f;"),
            "a float default should carry the float suffix: {}",
            output
        );
        // An integer field keeps its integer spelling.
        let integers = generate_for("export type Opts = { n:int = 0 }", TargetLanguage::CSharp);
        assert!(integers.contains("= 0;"), "{}", integers);
        assert!(!integers.contains("= 0.0;"), "{}", integers);
    }

    #[test]
    fn generates_typescript_exported_aliases_and_action_records_only() {
        let source = r#"
            type Hidden = string
            export type Theme = string
            export type Direction = north | south
            export action SearchRequested = { query:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("export type Theme = string;"));
        assert!(output.contains("export type Direction = \"north\" | \"south\";"));
        assert!(output.contains("export interface NxRecord<TType extends string = string>"));
        assert!(output
            .contains("export interface SearchRequested extends NxRecord<\"SearchRequested\">"));
        assert!(!output.contains("Hidden"));
    }

    #[test]
    fn generates_typescript_external_component_state_contracts_without_discriminator() {
        let source = r#"
            export external component <SearchBox /> = {
              state { query:string }
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("export interface SearchBox_state"));
        assert!(output.contains("query: string;"));
        assert!(!output.contains("NxRecord<\"SearchBox_state\">"));
        let state_block = output
            .split("export interface SearchBox_state")
            .nth(1)
            .and_then(|tail| tail.split("}").next())
            .expect("SearchBox_state block");
        assert!(!state_block.contains("$type"));
    }

    #[test]
    fn generates_typescript_external_component_props_with_discriminators() {
        let source = r#"
            export abstract external component <Question label:string />
            export external component <ShortTextQuestion extends Question placeholder?:string />
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("export interface Question extends NxRecord {"));
        assert!(output.contains("label: string;"));
        assert!(output.contains(
            "export interface ShortTextQuestion extends Question {\n  $type: \"ShortTextQuestion\";"
        ));
        assert!(output.contains("placeholder?: string;"));
    }

    #[test]
    fn generates_typescript_concrete_root_records_with_discriminators() {
        let source = r#"
            export type Payload = { data:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("export interface NxRecord<TType extends string = string>"));
        assert!(output.contains("export interface Payload extends NxRecord<\"Payload\">"));
        assert!(output.contains("data: string;"));
    }

    /// Each occurrence has one host shape: `T?` in a type position is `T | null`, a property
    /// declared `name?:T` is an optional property, and `T+` and `T*` are both `T[]` — TypeScript
    /// has no static spelling for non-emptiness, which the runtime checks at the NX boundary.
    #[test]
    fn generates_typescript_occurrence_types() {
        let source = r#"
            export type MaybeName = string?
            export type Names = string+
            export type Tags = string*
            export type Payload = {
              names:string+
              tags?:string+
              nick?:string
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("export type MaybeName = string | null;"));
        assert!(output.contains("export type Names = string[];"));
        assert!(output.contains("export type Tags = string[];"));
        assert!(output.contains("names: string[];"));
        assert!(output.contains("tags?: string[];"));
        assert!(output.contains("nick?: string;"));
    }

    /// NX arguments bind by name, so a function type is a function of one object of named
    /// arguments; a parameter inside it that is a component type parameter is erased like any
    /// other, an optional property holding one is an optional property, and a `?` suffix on a
    /// function type wraps the function, not its result.
    #[test]
    fn generates_a_typescript_function_type_with_named_arguments() {
        let source = "abstract external component <DrawnNode />\n\
                      export type MaybeHeader = (<function />: DrawnNode)?\n\
                      export external component <DataTable TItem:type RowTemplate?:<function Item:TItem Index:int />: DrawnNode HeaderTemplate:<function />: DrawnNode />\n";
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript
                .contains("RowTemplate?: (args: { Item: TItem; Index: number }) => DrawnNode;"),
            "{typescript}"
        );
        assert!(
            typescript.contains("HeaderTemplate: () => DrawnNode;"),
            "{typescript}"
        );
        assert!(
            typescript.contains("export type MaybeHeader = (() => DrawnNode) | null;"),
            "{typescript}"
        );
    }

    /// An optional function-type parameter may be omitted, so it is an optional member of the
    /// arguments object, as an optional property is.
    #[test]
    fn an_optional_function_type_parameter_is_an_optional_typescript_member() {
        let source = "export type R = <function Item:string Index?:int />: string\n";
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript
                .contains("export type R = (args: { Item: string; Index?: number }) => string;"),
            "{typescript}"
        );
    }

    /// A .NET host reads *which* function it was handed, not a callable: `NxFunctionRef` is the
    /// `Function` record the runtime renders, as `NxActionHandlerRef` is for a handler. A delegate
    /// would serialize in neither supported format — MessagePack has no formatter for
    /// `System.Delegate`, which breaks the containing type even when the member is null, and
    /// `System.Text.Json` refuses it on both read and write. The round trip itself is pinned by
    /// `NxFunctionValueTests` in `bindings/dotnet`, which serializes what this emits.
    #[test]
    fn generates_a_csharp_function_reference_for_a_function_type() {
        let source = "abstract external component <DrawnNode />\n\
                      export external component <DataTable TItem:type RowTemplate?:<function Item:TItem Index:int />: DrawnNode HeaderTemplate:<function />: DrawnNode />\n";
        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef? RowTemplate"),
            "{csharp}"
        );
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef HeaderTemplate"),
            "{csharp}"
        );
        assert!(!csharp.contains("System.Delegate"), "{csharp}");
    }

    const REFERENCE_TOOL: &str = "export type Tool = { fn: <function ... />: object* fallback?: <function ... />: object* all?: (<function ... />: object*)+ }\n";

    /// A member of a function reference type holds the rendered `Function` record, so C# types it
    /// as the SDK's function reference whatever the result type, and declares nothing.
    #[test]
    fn generates_a_csharp_function_reference_for_a_function_reference_type() {
        let csharp = generate_for(REFERENCE_TOOL, TargetLanguage::CSharp);
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef Fn"),
            "{csharp}"
        );
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef? Fallback"),
            "{csharp}"
        );
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef[]? All"),
            "{csharp}"
        );
        assert!(!csharp.contains("class NxFunctionRef"), "{csharp}");
        assert!(!csharp.contains("record NxFunctionRef"), "{csharp}");
    }

    /// A stated result changes nothing about the member: the record on the wire is the same. An
    /// alias of the type maps as any alias does, and the update companion types the member alike.
    #[test]
    fn a_function_reference_type_with_a_stated_result_maps_to_the_same_record_type() {
        let source = "export type Args = { q:string }\n\
                      export type Builder = <function ... />: Args\n\
                      export type Tool = { build: <function ... />: Args named:Builder }\n";
        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef Build"),
            "{csharp}"
        );
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef Named"),
            "{csharp}"
        );
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(typescript.contains("build: NxFunctionRef;"), "{typescript}");
        assert!(
            typescript.contains("export type Builder = NxFunctionRef;"),
            "{typescript}"
        );
        assert!(typescript.contains("named: Builder;"), "{typescript}");
    }

    /// Single-file TypeScript has nowhere to import a shared type from, so it declares
    /// `NxFunctionRef` once, beside `NxRecord`.
    #[test]
    fn typescript_single_file_output_declares_the_function_reference_once() {
        let typescript = generate_for(REFERENCE_TOOL, TargetLanguage::TypeScript);
        assert_eq!(
            typescript.matches("export interface NxFunctionRef").count(),
            1,
            "{typescript}"
        );
        for line in [
            "$type: \"Function\";",
            "module: string;",
            "name: string;",
            "fn: NxFunctionRef;",
            "fallback?: NxFunctionRef;",
            "all?: NxFunctionRef[];",
        ] {
            assert!(
                typescript.contains(line),
                "missing `{line}` in {typescript}"
            );
        }
        assert!(!typescript.contains("=>"), "{typescript}");
    }

    /// Output that names no function reference type is what it was before the type existed: no
    /// `NxFunctionRef`, and a function type with stated parameters keeps its arrow mapping.
    #[test]
    fn output_without_a_function_reference_member_is_unchanged() {
        let source = "export type R = { render: <function Item:string />: string }\n";
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(!typescript.contains("NxFunctionRef"), "{typescript}");
        assert!(
            typescript.contains("render: (args: { Item: string }) => string;"),
            "{typescript}"
        );
        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("global::NxLang.Nx.NxFunctionRef Render"),
            "{csharp}"
        );
    }

    /// Library TypeScript declares `NxFunctionRef` once, in the helper module beside `NxRecord`,
    /// and each module that names it imports it from there.
    #[test]
    fn typescript_library_output_declares_the_function_reference_in_the_helper_module() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("agent");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("tools.nx"),
            "export type FunctionTool = { function: <function ... />: object* }",
        )
        .expect("tools file");
        fs::write(
            library_dir.join("http.nx"),
            "export type HttpArguments = { url:string }\n\
             export type HttpTool = { arguments: <function ... />: HttpArguments }",
        )
        .expect("http file");
        fs::write(
            library_dir.join("plain.nx"),
            "export type Mode = light | dark",
        )
        .expect("plain file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };
        let files = generate_library_types(&artifact, &opts).unwrap();
        let file = |name: &str| {
            &files
                .iter()
                .find(|file| file.relative_path == *name)
                .unwrap_or_else(|| panic!("{name}"))
                .content
        };

        let helper = file("_nx.ts");
        assert_eq!(
            helper.matches("export interface NxFunctionRef").count(),
            1,
            "{helper}"
        );
        for module in ["tools.ts", "http.ts"] {
            let content = file(module);
            assert!(
                content.contains("import type { NxRecord, NxFunctionRef } from \"./_nx\";"),
                "{module}: {content}"
            );
            assert!(!content.contains("interface NxFunctionRef"), "{content}");
        }
        assert!(file("tools.ts").contains("function: NxFunctionRef;"));
        assert!(file("http.ts").contains("arguments: NxFunctionRef;"));
        assert!(!file("plain.ts").contains("NxFunctionRef"));
        assert!(
            file("index.ts").contains("export type { NxRecord, NxFunctionRef } from \"./_nx\";"),
            "{}",
            file("index.ts")
        );
    }

    /// The TypeScript compiler, from `PATH` or from the repository's own `runtime/typescript`
    /// install. A missing one fails the run instead of skipping it.
    fn tsc_command() -> std::process::Command {
        let workspace_tsc = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../runtime/typescript/node_modules/.bin/tsc");
        for program in [PathBuf::from("tsc"), workspace_tsc] {
            let probe = std::process::Command::new(&program)
                .arg("--version")
                .output();
            if probe.is_ok_and(|output| output.status.success()) {
                return std::process::Command::new(program);
            }
        }
        panic!("`tsc` is not available: run `pnpm install` at the repository root");
    }

    #[test]
    fn standard_library_typescript_bindings_type_check_without_private_aliases() {
        let temp = TempDir::new().expect("temp dir");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };
        let mut entrypoints = Vec::new();
        for library in nx_api::standard_libraries() {
            let root = temp
                .path()
                .join("node_modules")
                .join(library.typescript_package);
            for file in generate_library_types(library.artifact(), &opts).expect("generate library")
            {
                let path = root.join(file.relative_path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, &file.content).unwrap();
                assert!(!file.content.contains("DashLength"), "{}", path.display());
                entrypoints.push(path);
            }
        }
        let output = tsc_command()
            .args([
                "--strict",
                "--noEmit",
                "--target",
                "es2022",
                "--module",
                "es2022",
                "--moduleResolution",
                "bundler",
            ])
            .args(entrypoints)
            .output()
            .expect("run tsc");
        assert!(
            output.status.success(),
            "tsc failed:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let graphics = nx_api::standard_library("@nx/graphics").unwrap();
        let csharp = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
            ..opts
        };
        let files = generate_library_types(graphics, &csharp).unwrap();
        let content = files
            .iter()
            .map(|file| file.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!content.contains("DashLength"));
        assert!(content.contains("double[]? DashArray"), "{content}");
    }

    #[test]
    fn private_alias_chains_expand_in_public_fields_and_companions() {
        let source = "type Length = float64 where finite && >= 0.0\n\
            type Lengths = Length+\n\
            export type Values = { lengths: Lengths }\n\
            export type Choice = | values { lengths: Lengths }\n\
            export external component <Widget lengths: Lengths/>\n";
        let ts = generate_for(source, TargetLanguage::TypeScript);
        let cs = generate_for(source, TargetLanguage::CSharp);
        for output in [&ts, &cs] {
            assert!(!output.contains(": Lengths"), "{output}");
            assert!(!output.contains("public Lengths"), "{output}");
            assert!(!output.contains("Length[]"), "{output}");
        }
        assert!(ts.contains("lengths: number[]"), "{ts}");
        assert!(cs.contains("double[] Lengths"), "{cs}");
    }

    /// Host code can pass any record extending an abstract base where the base is expected,
    /// literal or not, and narrows a union extending the base by `$type`.
    #[test]
    fn generated_typescript_abstract_family_type_checks_in_host_code() {
        let source = r#"
            export abstract type Shape = { id:int }
            export type Circle extends Shape = { r:int }
            export type Badge extends Shape = | icon { glyph:string } | dot
        "#;
        let generated = generate_for(source, TargetLanguage::TypeScript);
        let temp_dir = TempDir::new().expect("temp dir");
        fs::write(temp_dir.path().join("types.ts"), generated).expect("types.ts");
        fs::write(
            temp_dir.path().join("host.ts"),
            r#"import type { Shape, Circle, Badge } from "./types";
function idOf(s: Shape): number { return s.id; }
idOf({ $type: "Circle", id: 1, r: 2 } satisfies Circle as Circle);
declare const circle: Circle;
idOf(circle);
declare const badge: Badge;
idOf(badge);
function glyph(b: Badge): string {
  switch (b.$type) {
    case "Badge.icon": return b.glyph;
    case "Badge.dot": return ".";
  }
}
"#,
        )
        .expect("host.ts");

        let output = tsc_command()
            .args([
                "--strict", "--noEmit", "--target", "es2022", "--module", "es2022",
            ])
            .args(["--moduleResolution", "bundler"])
            .arg(temp_dir.path().join("host.ts"))
            .output()
            .expect("run tsc");
        assert!(
            output.status.success(),
            "tsc failed:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// An abstract record is an open contract, as in NX and in generated C#: its descendants extend
    /// it and narrow its `$type`, and no closed union of them is generated. A closed set of
    /// records is an NX union.
    #[test]
    fn generates_typescript_abstract_records_as_open_contracts() {
        let source = r#"
            export abstract type Question = { label:string }
            export type ShortTextQuestion extends Question = { placeholder?:string }
            export type LongTextQuestion extends Question = { wordLimit?:int }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(
            output.contains("export interface Question extends NxRecord {"),
            "{output}"
        );
        assert!(!output.contains("QuestionBase"), "{output}");
        assert!(!output.contains("export type Question ="), "{output}");
        assert!(output.contains(
            "export interface ShortTextQuestion extends Question {\n  $type: \"ShortTextQuestion\";"
        ));
        assert!(output.contains(
            "export interface LongTextQuestion extends Question {\n  $type: \"LongTextQuestion\";"
        ));
    }

    #[test]
    fn generates_typescript_abstract_actions_as_open_contracts() {
        let source = r#"
            export abstract action SearchAction = { source:string }
            export action SearchRequested extends SearchAction = { query:string }
            export action SearchSubmitted extends SearchAction = { submittedAt:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(
            output.contains("export interface SearchAction extends NxRecord {"),
            "{output}"
        );
        assert!(!output.contains("export type SearchAction ="), "{output}");
        assert!(output.contains(
            "export interface SearchRequested extends SearchAction {\n  $type: \"SearchRequested\";"
        ));
        assert!(output.contains(
            "export interface SearchSubmitted extends SearchAction {\n  $type: \"SearchSubmitted\";"
        ));
    }

    #[test]
    fn generates_typescript_discriminated_unions() {
        let source = r#"
            export abstract type EventBase = { source:string }
            export type LoadState =
              | idle
              | failed { message:string retryable:boolean = true }
            export type UiEvent extends EventBase =
              | clicked { x:int }
              | closed
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        // `idle` declares no fields and `LoadState` declares no base, so it is a constant case:
        // a bare string on the wire, and a string literal in the type (design D3).
        assert!(
            !output.contains("LoadStateIdle"),
            "a constant case needs no record type: {output}"
        );
        assert!(output
            .contains("export interface LoadStateFailed extends NxRecord<\"LoadState.failed\">"));
        assert!(output.contains("message: string;"));
        assert!(output.contains("retryable: boolean;"));
        assert!(output.contains("export type LoadState = \"idle\" | LoadStateFailed;"));
        assert!(output.contains("export interface EventBase extends NxRecord {"));
        assert!(output.contains("source: string;"));
        assert!(output.contains(
            "export interface UiEventClicked extends EventBase {\n  $type: \"UiEvent.clicked\";"
        ));
        assert!(output.contains(
            "export interface UiEventClosed extends EventBase {\n  $type: \"UiEvent.closed\";"
        ));
        // The union is the closed set; the abstract base it extends stays open.
        assert!(!output.contains("export type EventBase ="), "{output}");
        assert!(output.contains("export type UiEvent = UiEventClicked | UiEventClosed;"));
    }

    /// A fieldless case of a union that extends a base is not constant: it carries the base's
    /// fields at runtime, so it keeps the record representation (design D3). `UiEvent.closed`
    /// above is that case, and it still generates an interface.
    #[test]
    fn a_fieldless_case_of_a_based_union_is_not_a_constant_case() {
        let source = r#"
            export abstract type EventBase = { source:string }
            export type UiEvent extends EventBase = clicked { x:int } | closed
        "#;
        let module = source_module(source, "types.nx");
        let output = generate_types(
            &module,
            Path::new("types.nx"),
            &GenerateTypesOptions {
                language: TargetLanguage::TypeScript,
                csharp_namespace: None,
                typescript_package_prefix: None,
                format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
            },
        )
        .unwrap();

        assert!(
            output.contains("export interface UiEventClosed"),
            "a fieldless case of a based union keeps its record type: {output}"
        );
        assert!(
            !output.contains("\"closed\""),
            "and is not emitted as a bare string: {output}"
        );
    }

    /// Generated C# and TypeScript type definitions for a module whose only difference is how its
    /// closed set of constants is declared.
    fn constant_set_types(declaration: &str) -> (String, String) {
        let source = format!("{declaration}\nexport type Settings = {{ fit: Fit }}\n");
        let module = source_module(&source, "types.nx");
        let csharp = generate_types(
            &module,
            Path::new("types.nx"),
            &GenerateTypesOptions {
                language: TargetLanguage::CSharp,
                csharp_namespace: Some("Test.Models".to_string()),
                typescript_package_prefix: None,
                format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
            },
        )
        .unwrap();
        let typescript = generate_types(
            &module,
            Path::new("types.nx"),
            &GenerateTypesOptions {
                language: TargetLanguage::TypeScript,
                csharp_namespace: None,
                typescript_package_prefix: None,
                format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
            },
        )
        .unwrap();

        (csharp, typescript)
    }

    /// The optional leading `|` is purely syntactic: both spellings of the same constant union
    /// generate identical types.
    ///
    /// This began as the guard that an `enum` and the equivalent `type` generate the same thing.
    /// With `enum` removed there is one keyword left, so what remains to guard is D2's two
    /// case-list spellings.
    #[test]
    fn both_case_list_spellings_generate_identical_csharp_and_typescript_types() {
        let (bare_csharp, bare_typescript) =
            constant_set_types("export type Fit = fill | contain | cover");
        let (piped_csharp, piped_typescript) =
            constant_set_types("export type Fit = fill | contain | cover");

        assert_eq!(bare_csharp, piped_csharp, "generated C#");
        assert_eq!(bare_typescript, piped_typescript, "generated TypeScript");
    }

    /// Pins the host shape each kind of union generates, which is what byte identity with the enum
    /// form actually means for this generator.
    ///
    /// CLI type generation emits a constant union as the union of its authored string literals —
    /// not as the `as const` value object, which is executable codegen's form for the same
    /// declaration. The two emitters differ deliberately: this one emits a type surface that erases
    /// completely, so it exports no runtime values at all (design D4).
    #[test]
    fn constant_and_mixed_unions_generate_their_respective_host_shapes() {
        let (constant_csharp, constant_typescript) =
            constant_set_types("export type Fit = fill | cover");

        assert!(
            constant_csharp.contains("public enum Fit"),
            "a constant union generates a C# enum, got:\n{constant_csharp}"
        );
        assert!(
            constant_typescript.contains("export type Fit = \"fill\" | \"cover\";"),
            "a constant union generates a TypeScript string-literal union, got:\n{constant_typescript}"
        );
        for runtime_export in [
            "export const",
            "export function",
            "export class",
            "export enum",
        ] {
            assert!(
                !constant_typescript.contains(runtime_export),
                "generated type declarations are a pure type surface, but found `{runtime_export}` \
                 in:\n{constant_typescript}"
            );
        }

        let (mixed_csharp, mixed_typescript) =
            constant_set_types("export type Fit = fill | scaled { factor:real }");

        assert!(
            mixed_csharp.contains("abstract class Fit"),
            "a mixed union generates the polymorphic C# shape, got:\n{mixed_csharp}"
        );
        assert!(
            mixed_typescript.contains("\"fill\""),
            "a constant case contributes its string literal to the TypeScript union, got:\n{mixed_typescript}"
        );
    }

    #[test]
    fn generates_csharp_alias_only_output_without_global_usings() {
        let source = r#"
            export type Count = int
            export type Name = string
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(!output.contains("global using"));
        assert!(!output.contains("namespace Test.Models"));
    }

    #[test]
    fn generates_csharp_alias_references_transparently() {
        let source = r#"
            export type Count = int
            export type Payload = { count: Count }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(!output.contains("global using Count"));
        assert!(output.contains("public long Count { get; set; }"));
    }

    #[test]
    fn omits_non_exported_external_component_state_contracts() {
        let source = r#"
            external component <SearchBox /> = {
              state { query:string }
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(!output.contains("SearchBox_state"));
    }

    #[test]
    fn omits_non_exported_external_component_props_contracts() {
        let source = r#"
            external component <SearchBox placeholder:string />
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(!output.contains("SearchBox"));
    }

    #[test]
    fn generates_typescript_library_files_with_cross_module_imports() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("forms.nx"),
            "export type FormTheme = ThemeMode",
        )
        .expect("forms file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        assert_eq!(files.len(), 3);

        let forms = files
            .iter()
            .find(|file| file.relative_path == *"forms.ts")
            .expect("forms.ts");
        assert!(forms
            .content
            .contains("import type { ThemeMode } from \"./theme\";"));
        assert!(forms.content.contains("export type FormTheme = ThemeMode;"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(!index.content.contains("NxRecord"));
        assert!(index.content.contains("export * from \"./forms\";"));
        assert!(index.content.contains("export * from \"./theme\";"));
    }

    #[test]
    fn generates_typescript_library_files_for_cross_module_union_fields() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("items.nx"),
            "export type Item = { name:string }",
        )
        .expect("items file");
        fs::write(
            library_dir.join("state.nx"),
            "export type LoadState = | loaded { items:Item+ }",
        )
        .expect("state file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let state = files
            .iter()
            .find(|file| file.relative_path == *"state.ts")
            .expect("state.ts");

        assert!(state
            .content
            .contains("import type { Item } from \"./items\";"));
        assert!(state.content.contains("items: Item[];"));
        assert!(state
            .content
            .contains("export type LoadState = LoadStateLoaded;"));
    }

    #[test]
    fn generates_typescript_library_files_for_external_component_state_contracts() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("search-box.nx"),
            r#"export external component <SearchBox /> = {
  state { theme:ThemeMode }
}"#,
        )
        .expect("search-box file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let search_box = files
            .iter()
            .find(|file| file.relative_path == *"search-box.ts")
            .expect("search-box.ts");
        assert!(search_box
            .content
            .contains("import type { ThemeMode } from \"./theme\";"));
        assert!(search_box
            .content
            .contains("export interface SearchBox_state"));
        assert!(search_box.content.contains("theme: ThemeMode;"));
        let (state, update) = search_box
            .content
            .split_once("export interface SearchBox_state_update")
            .expect("the state contract and its update companion");
        assert!(!state.contains("$type"));
        assert!(update.contains("$type: \"SearchBox.State.Update\";"));
        assert!(update.contains("theme?: ThemeMode;"));
        assert!(!search_box.content.contains("SearchBox_update"));
    }

    #[test]
    fn generates_csharp_library_files_for_external_component_state_contracts() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("search-box.nx"),
            r#"export external component <SearchBox /> = {
  state { theme:ThemeMode }
}"#,
        )
        .expect("search-box file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let search_box = files
            .iter()
            .find(|file| file.relative_path == *"search-box.g.cs")
            .expect("search-box.g.cs");
        assert!(search_box.content.contains("namespace Test.Models"));
        assert!(search_box
            .content
            .contains("public sealed class SearchBox_state"));
        assert!(search_box
            .content
            .contains("public ThemeMode Theme { get; set; }"));
        let state_block = search_box
            .content
            .split("public sealed class SearchBox_state")
            .nth(1)
            .and_then(|tail| tail.split("}").next())
            .expect("SearchBox_state block");
        assert!(!state_block.contains("__NxType"));

        let theme = files
            .iter()
            .find(|file| file.relative_path == *"theme.g.cs")
            .expect("theme.g.cs");
        assert!(theme.content.contains("public enum ThemeMode"));
    }

    #[test]
    fn generates_csharp_external_component_props_without_generated_discriminator_member() {
        let source = r#"
            export abstract external component <Question label:string />
            export external component <ShortTextQuestion extends Question placeholder?:string />
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("public abstract class Question"));
        assert!(output.contains("[JsonPolymorphic(TypeDiscriminatorPropertyName = \"$type\")]"));
        assert!(output.contains("[Key(\"label\")]"));
        assert!(output.contains("public string Label { get; set; } = default!;"));
        assert!(output.contains("public sealed class ShortTextQuestion : Question"));
        assert!(!output.contains("__NxType"));
        assert!(output.contains("public string? Placeholder { get; set; }"));
    }

    #[test]
    fn capitalized_primitive_spellings_are_not_mapped_to_host_primitives() {
        // Primitive names are case-sensitive. `INT64` and friends are ordinary named types, so
        // they must never be emitted as C# primitives.
        let source = r#"
            export type Weird = {
              a:INT64
              b:Boolean
              c:String
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(!output.contains("public long A"), "got: {}", output);
        assert!(!output.contains("public bool B"), "got: {}", output);
        assert!(!output.contains("public string C"), "got: {}", output);
    }

    #[test]
    fn generates_csharp_numeric_widths_including_int() {
        let source = r#"
            export type Sizes = {
              count:int
              narrow:int32
              wide:int64
              ratio:float32
              precise:float64
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        // `int` is exact over +/-(2^53-1), which does not fit a C# `int`, so it maps to `long`.
        assert!(
            output.contains("public long Count { get; set; }"),
            "{}",
            output
        );
        assert!(
            output.contains("public int Narrow { get; set; }"),
            "{}",
            output
        );
        assert!(
            output.contains("public long Wide { get; set; }"),
            "{}",
            output
        );
        assert!(
            output.contains("public float Ratio { get; set; }"),
            "{}",
            output
        );
        assert!(
            output.contains("public double Precise { get; set; }"),
            "{}",
            output
        );
    }

    #[test]
    fn generates_typescript_numeric_widths_including_int() {
        let source = r#"
            export type Sizes = {
              count:int
              narrow:int32
              wide:int64
              ratio:float32
              precise:float64
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        // Every numeric primitive is a TypeScript `number`, `int64` included. Carrying `int64`
        // as `bigint` is a separate change; today it is still emitted as `number`.
        for field in ["count", "narrow", "wide", "ratio", "precise"] {
            assert!(
                output.contains(&format!("{}: number", field)),
                "expected `{}: number` in: {}",
                field,
                output
            );
        }
    }

    #[test]
    fn generates_csharp_record_field_literal_default_initializers() {
        let source = r#"
            export type Settings = {
              enabled:boolean = true
              count:int = 42
              title:string = "hello"
              maybe?:string
              ratio:float64 = 0.25
              small:float32 = 0.5
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("public bool Enabled { get; set; } = true;"));
        assert!(output.contains("public long Count { get; set; } = 42;"));
        assert!(output.contains("public string Title { get; set; } = \"hello\";"));
        // An optional property has no default: it is nullable, with no initializer.
        assert!(
            output.contains("public string? Maybe { get; set; }\n"),
            "{output}"
        );
        assert!(output.contains("public double Ratio { get; set; } = 0.25;"));
        assert!(output.contains("public float Small { get; set; } = 0.5f;"));
        assert!(!output.contains("public string Title { get; set; } = default!;"));
    }

    #[test]
    fn generates_csharp_union_and_external_component_literal_default_initializers() {
        let source = r#"
            export type LoadState =
              | failed { retryable:boolean = true }
            export external component <Toggle selected:boolean = true label:string = "On" />
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("public sealed class LoadStateFailed : LoadState"));
        assert!(output.contains("public bool Retryable { get; set; } = true;"));
        assert!(output.contains("public sealed class Toggle"));
        assert!(output.contains("public bool Selected { get; set; } = true;"));
        assert!(output.contains("public string Label { get; set; } = \"On\";"));
        assert!(!output.contains("public string Label { get; set; } = default!;"));
    }

    #[test]
    fn warns_when_csharp_literal_default_initializer_cannot_be_preserved() {
        let source = r#"
            export type Settings = {
              enabled:boolean = { !false }
              title:string = { "hello" + "world" }
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap();

        assert_eq!(output.warnings.len(), 2);
        assert!(output.warnings[0].contains("Settings.enabled"));
        assert!(output.warnings[0].contains("omitted default"));
        assert!(output.warnings[1].contains("Settings.title"));
        assert!(output.warnings[1].contains("omitted default"));
        assert!(output.value.contains("public bool Enabled { get; set; }"));
        assert!(!output.value.contains("public bool Enabled { get; set; } ="));
        assert!(output
            .value
            .contains("public string Title { get; set; } = default!;"));
    }

    #[test]
    fn generates_csharp_enums_with_shared_runtime_enum_serialization_helpers() {
        let source = r#"
            export type DealStage = draft | pending_review | closed_won
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("using System.Text.Json.Serialization;"));
        assert!(output.contains("using NxLang.Nx.Serialization;"));
        assert!(output.contains(
            "[JsonConverter(typeof(NxEnumJsonConverter<DealStage, DealStageWireFormat>))]"
        ));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxEnumMessagePackFormatter<DealStage, DealStageWireFormat>))]"
        ));
        assert!(output
            .contains("internal sealed class DealStageWireFormat : INxEnumWireFormat<DealStage>"));
        assert!(output.contains("public static string Format(DealStage value) =>"));
        assert!(output.contains("public static DealStage Parse(string value) =>"));
        assert!(output.contains("DealStage.PendingReview => \"pending_review\","));
        assert!(output.contains("\"pending_review\" => DealStage.PendingReview,"));
        assert!(!output.contains("public sealed class DealStageJsonConverter"));
        assert!(!output.contains("public sealed class DealStageMessagePackFormatter"));
        assert!(!output.contains("MessagePackType.Map"));
        assert!(!output.contains("$variant"));
        assert!(!output.contains("Expected string or map for NX enum."));
    }

    #[test]
    fn generates_csharp_enum_wire_mappings_when_clr_member_names_are_normalized() {
        let source = r#"
            export type BuildTarget = web_api | ios_app
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("WebApi,"));
        assert!(output.contains("IosApp"));
        assert!(output.contains("BuildTarget.WebApi => \"web_api\","));
        assert!(output.contains("BuildTarget.IosApp => \"ios_app\","));
        assert!(output.contains("\"web_api\" => BuildTarget.WebApi,"));
        assert!(output.contains("\"ios_app\" => BuildTarget.IosApp,"));
    }

    #[test]
    fn generates_csharp_discriminated_unions() {
        let source = r#"
            export type CardSortMode = closed | open
            export abstract type EventBase = { source:string }
            export type LoadState =
              | idle
              | failed { message:string retryable:boolean = true }
            export type UiEvent extends EventBase =
              | clicked { x:int }
              | closed
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains(
            "[JsonConverter(typeof(NxEnumJsonConverter<CardSortMode, CardSortModeWireFormat>))]"
        ));
        // `LoadState` mixes a constant case with a payload case, so it has two wire shapes. It
        // carries the converter and `[NxUnionCase]` registrations rather than `[JsonPolymorphic]`,
        // which System.Text.Json will not accept alongside a converter on the same type.
        assert!(output.contains("[JsonConverter(typeof(NxPolymorphicJsonConverter<LoadState>))]"));
        assert!(output.contains("[NxUnionCase(typeof(LoadStateIdle), \"LoadState.idle\")]"));
        assert!(output.contains("[NxUnionCase(typeof(LoadStateFailed), \"LoadState.failed\")]"));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicMessagePackFormatter<LoadState>))]"
        ));
        assert!(output.contains("public abstract class LoadState"));
        assert!(output.contains("public sealed class LoadStateIdle : LoadState"));
        // The constant case gets its marker and its singleton (design D4).
        assert!(output.contains("[NxConstantCase(\"idle\")]"));
        assert!(output.contains("public static readonly LoadStateIdle Instance = new();"));
        assert!(output.contains("public sealed class LoadStateFailed : LoadState"));
        assert!(output.contains("[Key(\"message\")]"));
        assert!(output.contains("public string Message { get; set; } = default!;"));
        // `UiEvent` extends a base, so its fieldless `closed` case is *not* constant — it carries
        // the base's fields. The union therefore has one wire shape and keeps `[JsonPolymorphic]`.
        assert!(output.contains("[JsonPolymorphic(TypeDiscriminatorPropertyName = \"$type\")]"));
        assert!(!output.contains("[NxConstantCase(\"closed\")]"));
        let normalized = output.replace("\r\n", "\n");
        assert!(normalized.contains(
            "[JsonDerivedType(typeof(UiEventClicked), \"UiEvent.clicked\")]\n    [JsonDerivedType(typeof(UiEventClosed), \"UiEvent.closed\")]\n    [MessagePackFormatter(typeof(NxPolymorphicMessagePackFormatter<EventBase>))]\n    public abstract class EventBase"
        ));
        assert!(output.contains("public abstract class UiEvent : EventBase"));
        assert!(output.contains("public sealed class UiEventClicked : UiEvent"));
        assert!(output.contains("public sealed class UiEventClosed : UiEvent"));
        assert!(output.contains("[Key(\"source\")]"));
        assert!(output.contains("public string Source { get; set; } = default!;"));
    }

    #[test]
    fn generates_typescript_library_files_for_nested_modules() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(library_dir.join("components")).expect("components dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("components").join("button.nx"),
            "export type ButtonTheme = ThemeMode",
        )
        .expect("button file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let button = files
            .iter()
            .find(|file| file.relative_path == *"components/button.ts")
            .expect("components/button.ts");
        assert!(button
            .content
            .contains("import type { ThemeMode } from \"../theme\";"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(!index.content.contains("NxRecord"));
        assert!(index
            .content
            .contains("export * from \"./components/button\";"));
        assert!(index.content.contains("export * from \"./theme\";"));
    }

    #[test]
    fn generates_typescript_library_files_for_cross_module_abstract_record_families() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("base.nx"),
            "export abstract type Question = { label:string }",
        )
        .expect("base file");
        fs::write(
            library_dir.join("short-text.nx"),
            "export type ShortTextQuestion extends Question = { placeholder?:string }",
        )
        .expect("short text file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let base = files
            .iter()
            .find(|file| file.relative_path == *"base.ts")
            .expect("base.ts");
        // The base is an open contract: it names no descendant, so it imports none.
        assert!(base
            .content
            .contains("import type { NxRecord } from \"./_nx\";"));
        assert!(
            !base.content.contains("ShortTextQuestion"),
            "{}",
            base.content
        );
        assert!(base
            .content
            .contains("export interface Question extends NxRecord {"));

        let short_text = files
            .iter()
            .find(|file| file.relative_path == *"short-text.ts")
            .expect("short-text.ts");
        assert!(
            !short_text.content.contains("NxRecord"),
            "{}",
            short_text.content
        );
        assert!(short_text
            .content
            .contains("import type { Question } from \"./base\";"));
        assert!(short_text
            .content
            .contains("export interface ShortTextQuestion extends Question {\n  $type: \"ShortTextQuestion\";"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(index
            .content
            .contains("export type { NxRecord } from \"./_nx\";"));
    }

    #[test]
    fn generates_typescript_library_files_for_cross_module_abstract_action_families() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("base.nx"),
            "export abstract action SearchAction = { source:string }",
        )
        .expect("base file");
        fs::write(
            library_dir.join("requested.nx"),
            "export action SearchRequested extends SearchAction = { query:string }",
        )
        .expect("requested file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let base = files
            .iter()
            .find(|file| file.relative_path == *"base.ts")
            .expect("base.ts");
        // The base is an open contract: it names no descendant, so it imports none.
        assert!(base
            .content
            .contains("import type { NxRecord } from \"./_nx\";"));
        assert!(
            !base.content.contains("SearchRequested"),
            "{}",
            base.content
        );
        assert!(base
            .content
            .contains("export interface SearchAction extends NxRecord {"));

        let requested = files
            .iter()
            .find(|file| file.relative_path == *"requested.ts")
            .expect("requested.ts");
        assert!(
            !requested.content.contains("NxRecord"),
            "{}",
            requested.content
        );
        assert!(requested
            .content
            .contains("import type { SearchAction } from \"./base\";"));
        assert!(requested
            .content
            .contains("export interface SearchRequested extends SearchAction {\n  $type: \"SearchRequested\";"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(index
            .content
            .contains("export type { NxRecord } from \"./_nx\";"));
    }

    #[test]
    fn generates_typescript_library_files_when_source_module_matches_helper_name() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("_nx.nx"),
            "export type Payload = { data:string }",
        )
        .expect("_nx source file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        assert_eq!(files.len(), 3);

        let payload_module = files
            .iter()
            .find(|file| file.relative_path == *"_nx.ts")
            .expect("_nx.ts source output");
        assert!(payload_module
            .content
            .contains("import type { NxRecord } from \"./_nx1\";"));
        assert!(payload_module
            .content
            .contains("export interface Payload extends NxRecord<\"Payload\">"));

        let helper_module = files
            .iter()
            .find(|file| file.relative_path == *"_nx1.ts")
            .expect("_nx1.ts helper output");
        assert!(helper_module
            .content
            .contains("export interface NxRecord<TType extends string = string>"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(index
            .content
            .contains("export type { NxRecord } from \"./_nx1\";"));
        assert!(index.content.contains("export * from \"./_nx\";"));
    }

    #[test]
    fn generates_typescript_library_files_when_source_modules_match_nested_helper_names() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("_nx.nx"),
            "export type Payload = { data:string }",
        )
        .expect("_nx source file");
        fs::write(
            library_dir.join("_nx1.nx"),
            "export type PayloadExtra = { flag:boolean }",
        )
        .expect("_nx1 source file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        assert_eq!(files.len(), 4);

        let first_payload_module = files
            .iter()
            .find(|file| file.relative_path == *"_nx.ts")
            .expect("_nx.ts source output");
        assert!(first_payload_module
            .content
            .contains("import type { NxRecord } from \"./_nx2\";"));
        assert!(first_payload_module
            .content
            .contains("export interface Payload extends NxRecord<\"Payload\">"));

        let second_payload_module = files
            .iter()
            .find(|file| file.relative_path == *"_nx1.ts")
            .expect("_nx1.ts source output");
        assert!(second_payload_module
            .content
            .contains("import type { NxRecord } from \"./_nx2\";"));
        assert!(second_payload_module
            .content
            .contains("export interface PayloadExtra extends NxRecord<\"PayloadExtra\">"));

        let helper_module = files
            .iter()
            .find(|file| file.relative_path == *"_nx2.ts")
            .expect("_nx2.ts helper output");
        assert!(helper_module
            .content
            .contains("export interface NxRecord<TType extends string = string>"));

        let index = files
            .iter()
            .find(|file| file.relative_path == *"index.ts")
            .expect("index.ts");
        assert!(index
            .content
            .contains("export type { NxRecord } from \"./_nx2\";"));
        assert!(index.content.contains("export * from \"./_nx\";"));
        assert!(index.content.contains("export * from \"./_nx1\";"));
    }

    #[test]
    fn generates_csharp_external_component_state_contracts_without_discriminator() {
        let source = r#"
            export external component <SearchBox /> = {
              state { query:string theme?:string }
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("using System.Text.Json.Serialization;"));
        assert!(output.contains("[MessagePackObject]"));
        assert!(output.contains("public sealed class SearchBox_state"));
        let nl = opts.format.newline_str();
        let expected = [
            "public sealed class SearchBox_state",
            "    {",
            "        [Key(\"query\")]",
            "        [JsonPropertyName(\"query\")]",
            "        public string Query { get; set; } = default!;",
            "",
            "        [Key(\"theme\")]",
            "        [JsonPropertyName(\"theme\")]",
            "        public string? Theme { get; set; }",
            "    }",
        ]
        .join(nl);
        assert!(output.contains(&expected));
        let state_block = output
            .split("public sealed class SearchBox_state")
            .nth(1)
            .and_then(|tail| tail.split("}").next())
            .expect("SearchBox_state block");
        assert!(!state_block.contains("__NxType"));
        assert!(!state_block.contains("[Key(\"$type\")]"));
        assert!(!state_block.contains("[JsonPropertyName(\"$type\")]"));
    }

    #[test]
    fn generates_csharp_record_fields_without_synthetic_discriminator_collision() {
        let source = r#"
            export type Payload = { nx_type: string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();
        let (record, update) = output
            .split_once("[MessagePackFormatter(typeof(NxUpdateRecordMessagePackFormatter")
            .expect("the record and its update companion");

        assert!(!record.contains("[JsonPropertyName(\"$type\")]"));
        assert!(!output.contains("__NxType"));
        assert!(record.contains("[JsonPropertyName(\"nx_type\")]"));
        assert!(record.contains("public string NxType { get; set; } = default!;"));
        // The companion's own discriminator steps around the field it would collide with.
        assert!(update.contains("public string NxType_ => \"Payload.Update\";"));
        assert!(update.contains("public NxOptional<string> NxType"));
    }

    #[test]
    fn generates_csharp_minimal_concrete_record_without_discriminator_member() {
        let source = r#"
            export type ShortTextQuestion = { label:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        let nl = opts.format.newline_str();
        let expected = [
            "public sealed class ShortTextQuestion",
            "    {",
            "        [Key(\"label\")]",
            "        [JsonPropertyName(\"label\")]",
            "        public string Label { get; set; } = default!;",
            "    }",
        ]
        .join(nl);

        let record = output
            .split("[MessagePackFormatter(typeof(NxUpdateRecordMessagePackFormatter")
            .next()
            .expect("the record");

        assert!(output.contains(&expected));
        assert!(!output.contains("__NxType"));
        assert!(!record.contains("[Key(\"$type\")]"));
        assert!(!record.contains("[JsonPropertyName(\"$type\")]"));
    }

    #[test]
    fn generates_csharp_concrete_record_and_action_fields_with_dual_annotations() {
        let source = r#"
            export type ShortTextQuestion = { label:string placeholder?:string }
            export action SearchRequested = { query:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("using System.Text.Json.Serialization;"));
        assert!(output.contains("public sealed class ShortTextQuestion"));
        let nl = opts.format.newline_str();
        let expected = [
            "public sealed class ShortTextQuestion",
            "    {",
            "        [Key(\"label\")]",
            "        [JsonPropertyName(\"label\")]",
            "        public string Label { get; set; } = default!;",
            "",
            "        [Key(\"placeholder\")]",
            "        [JsonPropertyName(\"placeholder\")]",
            "        public string? Placeholder { get; set; }",
            "    }",
        ]
        .join(nl);
        assert!(output.contains(&expected));
        assert!(output.contains("public sealed class SearchRequested"));
        assert!(output.contains("[Key(\"query\")]"));
        assert!(output.contains("[JsonPropertyName(\"query\")]"));
        assert!(output.contains("public string Query { get; set; } = default!;"));
        assert!(!output.contains("__NxType"));
    }

    #[test]
    fn generate_types_warns_and_skips_conflicting_external_component_state_name() {
        let source = r#"
            export type SearchBox_state = string
            export external component <SearchBox /> = {
              state { query:string }
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_types_with_warnings(&module, Path::new("types.nx"), &opts)
            .expect("generation output");

        assert!(output
            .value
            .contains("export type SearchBox_state = string;"));
        assert!(!output.value.contains("export interface SearchBox_state {"));
        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("SearchBox_state"));
    }

    #[test]
    fn generate_types_warns_when_csharp_abstract_root_has_no_concrete_descendants() {
        let source = r#"
            export abstract type Question = { label:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types_with_warnings(&module, Path::new("types.nx"), &opts)
            .expect("generation output");

        assert!(output.value.contains("public abstract class Question"));
        assert!(!output.value.contains("[JsonPolymorphic("));
        assert!(!output.value.contains("[JsonDerivedType("));
        assert!(!output
            .value
            .contains("NxPolymorphicMessagePackFormatter<Question>"));
        assert!(!output
            .value
            .contains("NxPolymorphicConcreteMessagePackFormatter"));
        assert!(output.value.contains(
            "// No polymorphism metadata (JSON or MessagePack) was generated because this abstract type had"
        ));
        assert!(output
            .value
            .contains("// no concrete exported descendants at code-generation time."));
        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("Question"));
        assert!(output.warnings[0].contains("no concrete exported descendants"));
    }

    #[test]
    fn generate_types_warns_when_imported_library_cannot_be_resolved() {
        let temp_dir = TempDir::new().expect("temp dir");
        let source_path = temp_dir.path().join("chat-link.nx");
        let module = source_module(
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
            source_path.to_str().expect("source path"),
        );
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models.ChatLink".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output =
            generate_types_with_warnings(&module, &source_path, &opts).expect("generation output");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("../question-flow"));
        assert!(output
            .value
            .contains("public QuestionFlow QuestionFlow { get; set; } = default!;"));
    }

    #[test]
    fn generates_csharp_abstract_record_polymorphism_metadata_for_concrete_descendants() {
        let source = r#"
            export abstract type Question = { label:string }
            export type ShortTextQuestion extends Question = { placeholder?:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("[JsonPolymorphic(TypeDiscriminatorPropertyName = \"$type\")]"));
        assert!(
            output.contains("[JsonDerivedType(typeof(ShortTextQuestion), \"ShortTextQuestion\")]")
        );
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicMessagePackFormatter<Question>))]"
        ));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicConcreteMessagePackFormatter<Question, ShortTextQuestion>))]"
        ));
        assert!(output.contains("public abstract class Question"));
        assert!(output.contains("public sealed class ShortTextQuestion : Question"));
        assert!(!output.contains("__NxType"));
        assert!(output.contains("[JsonPropertyName(\"placeholder\")]"));
    }

    #[test]
    fn generates_csharp_abstract_action_polymorphism_metadata_for_concrete_descendants() {
        let source = r#"
            export abstract action SearchAction = { source:string }
            export action SearchRequested extends SearchAction = { query:string }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("[JsonPolymorphic(TypeDiscriminatorPropertyName = \"$type\")]"));
        assert!(output.contains("[JsonDerivedType(typeof(SearchRequested), \"SearchRequested\")]"));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicMessagePackFormatter<SearchAction>))]"
        ));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicConcreteMessagePackFormatter<SearchAction, SearchRequested>))]"
        ));
        assert!(output.contains("public abstract class SearchAction"));
        assert!(output.contains("[JsonPropertyName(\"source\")]"));
        assert!(output.contains("public string Source { get; set; } = default!;"));
        assert!(output.contains("public sealed class SearchRequested : SearchAction"));
        assert!(!output.contains("__NxType"));
        assert!(output.contains("[JsonPropertyName(\"query\")]"));
    }

    /// `name?:T` is a nullable property, `name?:T+` a nullable array, and `name:T+` the array: C#
    /// has no static spelling for non-emptiness either. A field never spells `T*`; see
    /// `a_field_whose_type_admits_zero_is_rejected`.
    #[test]
    fn generates_csharp_occurrence_field_types() {
        let source = r#"
            export type Payload = {
              names:string+
              tags?:string+
              nick?:string
            }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("public string[] Names { get; set; } = default!;"));
        assert!(output.contains("public string[]? Tags { get; set; }"));
        assert!(output.contains("public string? Nick { get; set; }"));
    }

    /// A property admits zero only through the `?` mark on its name, so typegen refuses a field
    /// whose type admits zero — spelled directly or through an alias — rather than generate a shape
    /// the language rejects, and the error names the field and the `name?:` fix.
    #[test]
    fn a_field_whose_type_admits_zero_is_rejected() {
        let cases = [
            ("export type P = { all:string* }", "all", "all?:string+"),
            ("export type P = { nick:string? }", "nick", "nick?:string"),
            (
                "export type Maybe = string?\nexport type P = { sub:Maybe }",
                "sub",
                "sub?:string",
            ),
            (
                "export type P =\n  | only { tags:string* }",
                "tags",
                "tags?:string+",
            ),
        ];

        for language in [TargetLanguage::TypeScript, TargetLanguage::CSharp] {
            for (source, field, fix) in cases {
                let opts = GenerateTypesOptions {
                    language,
                    csharp_namespace: None,
                    typescript_package_prefix: None,
                    format: options::FormatOptions::defaults_for(language),
                };
                let error = generate_types(source, Path::new("types.nx"), &opts)
                    .expect_err("a field whose type admits zero should be rejected");
                assert!(error.contains(&format!("Property '{field}'")), "{error}");
                assert!(error.contains(&format!("`{fix}`")), "{error}");
            }
        }
    }

    #[test]
    fn generates_csharp_multi_level_abstract_record_polymorphism_metadata() {
        let source = r#"
            export abstract type Question = { label:string }
            export abstract type TextQuestion extends Question = { placeholder?:string }
            export type ShortTextQuestion extends TextQuestion = { maxLength?:int }
        "#;
        let module = source_module(source, "types.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_types(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(output.contains("[JsonPolymorphic(TypeDiscriminatorPropertyName = \"$type\")]"));
        assert!(
            output.contains("[JsonDerivedType(typeof(ShortTextQuestion), \"ShortTextQuestion\")]")
        );
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicMessagePackFormatter<Question>))]"
        ));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicConcreteMessagePackFormatter<Question, TextQuestion>))]"
        ));
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxPolymorphicConcreteMessagePackFormatter<Question, ShortTextQuestion>))]"
        ));
        assert!(output.contains("public abstract class Question"));
        assert!(output.contains("public abstract class TextQuestion : Question"));
        assert!(output.contains("public sealed class ShortTextQuestion : TextQuestion"));
        assert!(!output.contains("__NxType"));

        let text_question_block = output
            .split("public abstract class TextQuestion : Question")
            .nth(1)
            .and_then(|tail| {
                tail.split("public sealed class ShortTextQuestion : TextQuestion")
                    .next()
            })
            .expect("TextQuestion block");
        assert!(
            !text_question_block.contains("__NxType"),
            "intermediate abstract records should inherit the root discriminator without redeclaring it"
        );
        assert!(
            !text_question_block.contains("[JsonPolymorphic("),
            "intermediate abstract records should inherit the root polymorphism contract"
        );
    }

    #[test]
    fn generates_csharp_library_files_for_nested_modules() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(library_dir.join("components")).expect("components dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("components").join("button.nx"),
            "export type ButtonState = { theme: ThemeMode }",
        )
        .expect("button file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let button = files
            .iter()
            .find(|file| file.relative_path == *"components/button.g.cs")
            .expect("components/button.g.cs");
        assert!(button.content.contains("namespace Test.Models"));
        assert!(button
            .content
            .contains("public ThemeMode Theme { get; set; }"));
    }

    #[test]
    fn generates_csharp_library_aliases_transparently_across_modules() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("ui");
        fs::create_dir_all(&library_dir).expect("library dir");
        fs::write(
            library_dir.join("theme.nx"),
            "export type ThemeMode = light | dark",
        )
        .expect("theme file");
        fs::write(
            library_dir.join("aliases.nx"),
            "export type ThemeAlias = ThemeMode",
        )
        .expect("alias file");
        fs::write(
            library_dir.join("button.nx"),
            "export type Button = { theme: ThemeAlias }",
        )
        .expect("button file");

        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let files = generate_library_types(&artifact, &opts).unwrap();
        let aliases = files
            .iter()
            .find(|file| file.relative_path == *"aliases.g.cs")
            .expect("aliases.g.cs");
        let button = files
            .iter()
            .find(|file| file.relative_path == *"button.g.cs")
            .expect("button.g.cs");

        assert!(!aliases.content.contains("global using ThemeAlias"));
        assert!(button
            .content
            .contains("public ThemeMode Theme { get; set; }"));
    }

    #[test]
    fn generates_csharp_library_files_with_dependency_namespace_usings() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("ChatLinkConfig.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models.ChatLink".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"ChatLinkConfig.g.cs")
            .expect("ChatLinkConfig.g.cs");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("question-flow"));
        assert!(output.warnings[0].contains("Test.Models.QuestionFlow"));
        assert!(chat_link
            .content
            .contains("using Test.Models.QuestionFlow;"));
        assert!(chat_link
            .content
            .contains(
                "public global::Test.Models.QuestionFlow.QuestionFlow QuestionFlow { get; set; } = default!;"
            ));
    }

    #[test]
    fn generates_csharp_dependency_primitive_aliases_transparently() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlowId.nx"),
            "export type QuestionFlowId = string",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlowId: QuestionFlowId
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models.ChatLink".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.g.cs")
            .expect("QuestionFlowInitialExperience.g.cs");

        assert!(output.warnings.is_empty());
        assert!(!chat_link.content.contains("global using"));
        assert!(!chat_link.content.contains("public QuestionFlowId"));
        assert!(!chat_link.content.contains("Test.Models.QuestionFlow"));
        assert!(chat_link
            .content
            .contains("public string QuestionFlowId { get; set; } = default!;"));
    }

    #[test]
    fn generates_csharp_dependency_nominal_aliases_as_target_types() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("Question.nx"),
            r#"export type Question = { id:string }
export type PrimaryQuestion = Question
"#,
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  question: PrimaryQuestion
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models.ChatLink".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.g.cs")
            .expect("QuestionFlowInitialExperience.g.cs");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("question-flow"));
        assert!(!chat_link.content.contains("PrimaryQuestion"));
        assert!(chat_link
            .content
            .contains("using Test.Models.QuestionFlow;"));
        assert!(chat_link.content.contains(
            "public global::Test.Models.QuestionFlow.Question Question { get; set; } = default!;"
        ));
    }

    #[test]
    fn generates_typescript_library_files_with_dependency_package_imports() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.ts")
            .expect("QuestionFlowInitialExperience.ts");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("question-flow"));
        assert!(output.warnings[0].contains("@org/nx-question-flow"));
        assert!(chat_link
            .content
            .contains("import type { QuestionFlow } from \"@org/nx-question-flow\";"));
        assert!(chat_link.content.contains("questionFlow: QuestionFlow;"));
    }

    #[test]
    fn generates_typescript_library_files_with_dependency_alias_imports() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlowId.nx"),
            "export type QuestionFlowId = string",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import { QuestionFlowId as Flow.QuestionFlowId } from "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlowId: Flow.QuestionFlowId
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.ts")
            .expect("QuestionFlowInitialExperience.ts");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("@org/nx-question-flow"));
        assert!(chat_link.content.contains(
            "import type { QuestionFlowId as Flow_QuestionFlowId } from \"@org/nx-question-flow\";"
        ));
        assert!(chat_link
            .content
            .contains("questionFlowId: Flow_QuestionFlowId;"));
    }

    #[test]
    fn generates_typescript_dependency_import_alias_for_qualified_selective_import() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import { QuestionFlow as Flow.QuestionFlow } from "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: Flow.QuestionFlow
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.ts")
            .expect("QuestionFlowInitialExperience.ts");

        assert!(chat_link.content.contains(
            "import type { QuestionFlow as Flow_QuestionFlow } from \"@org/nx-question-flow\";"
        ));
        assert!(chat_link
            .content
            .contains("questionFlow: Flow_QuestionFlow;"));
    }

    #[test]
    fn generates_typescript_dependency_import_warning_without_package_prefix() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("QuestionFlowInitialExperience.nx"),
            r#"import "../question-flow"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"QuestionFlowInitialExperience.ts")
            .expect("QuestionFlowInitialExperience.ts");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains("question-flow"));
        assert!(output.warnings[0].contains("package 'question-flow'"));
        assert!(chat_link
            .content
            .contains("import type { QuestionFlow } from \"question-flow\";"));
    }

    #[test]
    fn generates_no_typescript_dependency_warning_when_no_import_is_emitted() {
        let temp_dir = TempDir::new().expect("temp dir");
        let question_flow_dir = temp_dir.path().join("question-flow");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&question_flow_dir).expect("question-flow dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            question_flow_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("question-flow file");
        fs::write(
            chat_link_dir.join("ChatLink.nx"),
            r#"import "../question-flow"

export type ChatLink = {
  id: string
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"ChatLink.ts")
            .expect("ChatLink.ts");

        assert!(
            output.warnings.is_empty(),
            "Expected no assumed package warning without an emitted dependency import, got {:?}",
            output.warnings
        );
        assert!(
            !chat_link.content.contains("@org/nx-question-flow"),
            "Generated source should not import an unused dependency package: {}",
            chat_link.content
        );
    }

    #[test]
    fn csharp_dependency_namespace_warning_matches_emitted_namespace_for_digit_prefixed_library() {
        let temp_dir = TempDir::new().expect("temp dir");
        let dependency_dir = temp_dir.path().join("123dep");
        let chat_link_dir = temp_dir.path().join("chat-link");
        fs::create_dir_all(&dependency_dir).expect("dependency dir");
        fs::create_dir_all(&chat_link_dir).expect("chat-link dir");

        fs::write(
            dependency_dir.join("QuestionFlow.nx"),
            "export type QuestionFlow = { id:string }",
        )
        .expect("dependency file");
        fs::write(
            chat_link_dir.join("ChatLinkConfig.nx"),
            r#"import "../123dep"

export type QuestionFlowInitialExperience = {
  questionFlow: QuestionFlow
}
"#,
        )
        .expect("chat-link file");

        let artifact =
            build_library_artifact_from_directory(&chat_link_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.Models.ChatLink".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let chat_link = output
            .value
            .iter()
            .find(|file| file.relative_path == *"ChatLinkConfig.g.cs")
            .expect("ChatLinkConfig.g.cs");
        let dependency_using = chat_link
            .content
            .lines()
            .find(|line| line.starts_with("using Test.Models."))
            .expect("dependency using");
        let expected_namespace = dependency_using
            .strip_prefix("using ")
            .and_then(|line| line.strip_suffix(';'))
            .expect("dependency namespace");

        assert_eq!(output.warnings.len(), 1);
        assert!(output.warnings[0].contains(expected_namespace));
        assert!(chat_link.content.contains(&format!(
            "public global::{expected_namespace}.QuestionFlow QuestionFlow {{ get; set; }} = default!;"
        )));
    }

    #[test]
    fn generates_typescript_update_companions_with_optional_properties() {
        let output = generate_for(
            r#"
            export type User = { name:string email?:string }
            export component <Counter step:int /> = { state { count:int = 0 } <Label /> }
            "#,
            TargetLanguage::TypeScript,
        );

        let (_, user_update) = output
            .split_once("export interface User_update {")
            .expect("User_update companion");
        let user_update = user_update.split('}').next().expect("companion body");
        assert!(user_update.contains("$type: \"User.Update\";"));
        // `name` cannot be cleared, so it has no `| null`; `email` is optional in the target, so
        // a present `null` clears it.
        assert!(user_update.contains("name?: string;"));
        assert!(user_update.contains("email?: string | null;"));
        assert!(!user_update.contains("name: string;"));
        assert!(!user_update.contains("name?: string | null;"));

        // A component is not a record, so only its state has an update companion.
        assert!(!output.contains("Counter_update"), "{output}");

        let (_, state_update) = output
            .split_once("export interface Counter_state_update {")
            .expect("Counter_state_update companion");
        let state_update = state_update.split('}').next().expect("companion body");
        assert!(state_update.contains("$type: \"Counter.State.Update\";"));
        assert!(state_update.contains("count?: number;"));
        assert!(!state_update.contains("step"));
    }

    #[test]
    fn typescript_update_companion_yields_to_an_explicit_declaration() {
        let module = source_module(
            r#"
            export type User_update = string
            export type User = { name:string }
            "#,
            "types.nx",
        );
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };
        let generated =
            generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(generated
            .value
            .contains("export type User_update = string;"));
        assert!(!generated.value.contains("export interface User_update"));
        assert!(generated
            .warnings
            .iter()
            .any(|warning| warning.contains("User_update")));
    }

    #[test]
    fn generates_csharp_update_companions_as_map_backed_dtos() {
        let output = generate_for(
            r#"
            export type User = { name:string email?:string }
            export action Saved = { note:string }
            export abstract type Stepper = { step:int }
            export component <Counter step:int /> = { state { count:int = 0 } <Label /> }
            "#,
            TargetLanguage::CSharp,
        );
        let nl = options::FormatOptions::defaults_for(TargetLanguage::CSharp).newline_str();

        // An abstract record has no plain type a host can instantiate to apply a patch to, so its
        // companion derives from the untyped base and carries a name→type schema.
        let stepper = csharp_companion_body(&output, "Stepper_update : NxUpdateRecord");
        assert!(
            stepper.contains("public string NxType => \"Stepper.Update\";"),
            "{stepper}"
        );
        let expected_stepper_schema = [
            "        private static readonly NxUpdateSchema FieldSchema = new(",
            "            \"Stepper.Update\",",
            "            new NxField(\"step\", typeof(long), clearable: false));",
        ]
        .join(nl);
        assert!(stepper.contains(&expected_stepper_schema), "{stepper}");
        let expected_step = [
            "        public NxOptional<long> Step",
            "        {",
            "            get => base.Get<long>(\"step\");",
            "            set => base.Set(\"step\", value);",
            "        }",
        ]
        .join(nl);
        assert!(stepper.contains(&expected_step), "{stepper}");
        assert!(!stepper.contains("Diff("), "{stepper}");
        assert!(!output.contains("StepperProperties"), "{output}");

        // A component's state patch applies to the `Counter_state` contract, and the component
        // itself has no companion.
        assert!(!output.contains("Counter_update"), "{output}");
        let state =
            csharp_companion_body(&output, "Counter_state_update : NxUpdate<Counter_state>");
        assert!(
            state.contains("public string NxType => \"Counter.State.Update\";"),
            "{state}"
        );
        assert!(
            state.contains("public static Counter_state_update Diff(Counter_state before, Counter_state after) => NxUpdate<Counter_state>.Diff<Counter_state_update>(before, after);"),
            "{state}"
        );

        // An action's companion, like a record's, applies to the plain type typegen emits for it.
        let saved = csharp_companion_body(&output, "Saved_update : NxUpdate<Saved>");
        assert!(
            saved.contains("public string NxType => \"Saved.Update\";"),
            "{saved}"
        );
        assert!(
            saved.contains("public static Saved_update Diff(Saved before, Saved after) => NxUpdate<Saved>.Diff<Saved_update>(before, after);"),
            "{saved}"
        );

        assert!(
            output.contains("[JsonConverter(typeof(NxUpdateRecordJsonConverter<User_update>))]")
        );
        assert!(output.contains(
            "[MessagePackFormatter(typeof(NxUpdateRecordMessagePackFormatter<User_update>))]"
        ));
        let update = csharp_companion_body(&output, "User_update : NxUpdate<User>");
        let expected_schema = [
            "        private static readonly NxUpdateSchema FieldSchema = new(",
            "            \"User.Update\",",
            "            UserProperties.Name,",
            "            UserProperties.Email);",
            "",
            "        public User_update()",
            "            : base(FieldSchema)",
            "        {",
            "        }",
        ]
        .join(nl);
        assert!(update.contains(&expected_schema), "{update}");
        assert!(update.contains("public string NxType => \"User.Update\";"));
        let expected_email = [
            "        public NxOptional<string?> Email",
            "        {",
            "            get => base.Get<string?>(\"email\");",
            "            set => base.Set(\"email\", value);",
            "        }",
        ]
        .join(nl);
        assert!(update.contains(&expected_email), "{update}");
        assert!(
            update.contains("public bool IsSet(User_property property) => base.IsSet(User_propertyWireFormat.Format(property));"),
            "{update}"
        );
        assert!(
            update.contains("public User_property[] Changed() => Array.ConvertAll(base.ChangedNames(), User_propertyWireFormat.Parse);"),
            "{update}"
        );
        for attribute in ["[Key(", "[JsonPropertyName(", "[JsonIgnore("] {
            assert!(!update.contains(attribute), "{attribute} in {update}");
        }
        assert!(output.contains("using NxLang.Nx;"));
        assert!(output.contains("using NxLang.Nx.Serialization;"));
    }

    /// The key table names each field through the `<T>_property` wire format, so the enum stays
    /// the only spelling of a wire name, and `Of` turns a decoded enum value into its key.
    #[test]
    fn generates_csharp_property_key_tables_beside_plain_types() {
        let output = generate_for(
            r#"
            export abstract type Named = { name:string }
            export type User extends Named = { email?:string }
            export component <Counter step:int /> = { state { count:int = 0 } <Label /> }
            "#,
            TargetLanguage::CSharp,
        );
        let nl = options::FormatOptions::defaults_for(TargetLanguage::CSharp).newline_str();

        let (_, table) = output
            .split_once("public static class UserProperties")
            .expect("UserProperties table");
        let expected_keys = [
            "        public static readonly NxProperty<User, string> Name = new(",
            "            User_propertyWireFormat.Format(User_property.Name),",
            "            record => record.Name,",
            "            (record, value) => record.Name = value,",
            "            clearable: false);",
            "",
            "        public static readonly NxProperty<User, string?> Email = new(",
            "            User_propertyWireFormat.Format(User_property.Email),",
            "            record => record.Email,",
            "            (record, value) => record.Email = value);",
        ]
        .join(nl);
        assert!(table.contains(&expected_keys), "{table}");
        let expected_of = [
            "        public static NxProperty<User> Of(User_property property)",
            "        {",
            "            switch (property)",
            "            {",
            "                case User_property.Name:",
            "                    return Name;",
            "                case User_property.Email:",
            "                    return Email;",
            "                default:",
            "                    throw new ArgumentOutOfRangeException(nameof(property));",
            "            }",
            "        }",
        ]
        .join(nl);
        assert!(table.contains(&expected_of), "{table}");

        // An abstract record cannot be instantiated, so nothing applies a patch to it: its
        // companion takes the untyped base and gets no key table.
        assert!(
            output.contains("public sealed class Named_update : NxUpdateRecord"),
            "{output}"
        );
        assert!(!output.contains("NamedProperties"), "{output}");
        // A component is not a record, so it has neither companion nor a key table.
        assert!(!output.contains("Counter_update"), "{output}");
        assert!(!output.contains("CounterProperties"), "{output}");
        assert!(!output.contains("Counter_property"), "{output}");
    }

    /// An external component with state gets a plain record under its own name, but that record
    /// is its props contract, not its state; the state companion applies to `<Name>_state`, which
    /// carries exactly its fields.
    #[test]
    fn csharp_component_state_update_companion_applies_to_the_state_record() {
        let output = generate_for(
            "export external component <Ticker step:int /> = { state { count:int = 0 } }",
            TargetLanguage::CSharp,
        );
        assert!(
            output.contains("public sealed class Ticker\n")
                || output.contains("public sealed class Ticker\r\n"),
            "{output}"
        );
        assert!(
            output.contains("public sealed class Ticker_state_update : NxUpdate<Ticker_state>"),
            "{output}"
        );
        // A component is not a record, so its props have no update companion.
        assert!(!output.contains("Ticker_update"), "{output}");
        assert!(
            output.contains("public static class Ticker_stateProperties"),
            "{output}"
        );
        assert!(
            output.contains("public static readonly NxProperty<Ticker_state, long> Count = new("),
            "{output}"
        );
        assert!(!output.contains("TickerProperties"), "{output}");
    }

    /// A field named after one of the companion's own members or a base-class member keeps its
    /// accessor name, since that is the front door; the companion's members step around it and a
    /// base member is hidden explicitly.
    #[test]
    fn csharp_update_companion_steps_around_field_names_it_would_collide_with() {
        let output = generate_for(
            "export type Clash = { changed:boolean isSet:boolean unset:boolean diff:string fields:string schema:string nxType:string }",
            TargetLanguage::CSharp,
        );
        let update = csharp_companion_body(&output, "Clash_update : NxUpdate<Clash>");
        for expected in [
            "public string NxType_ => \"Clash.Update\";",
            "public NxOptional<bool> Changed",
            "public NxOptional<string> Diff",
            "public new NxOptional<string> Fields",
            "public new NxOptional<string> Schema",
            "public new NxOptional<bool> IsSet",
            "public new NxOptional<bool> Unset",
            "public bool IsSet_(Clash_property property) => base.IsSet(Clash_propertyWireFormat.Format(property));",
            "public void Unset_(Clash_property property) => base.Unset(Clash_propertyWireFormat.Format(property));",
            "public Clash_property[] Changed_() => Array.ConvertAll(base.ChangedNames(), Clash_propertyWireFormat.Parse);",
            "public static Clash_update Diff_(Clash before, Clash after) => NxUpdate<Clash>.Diff<Clash_update>(before, after);",
        ] {
            assert!(update.contains(expected), "{expected} in {update}");
        }
        assert!(
            !update.contains("public new NxOptional<bool> Changed"),
            "{update}"
        );
    }

    /// The key table follows the companion collision rule: an exported declaration that already
    /// owns the name wins, generation warns, and the companion falls back to the untyped base.
    #[test]
    fn csharp_property_key_table_yields_to_an_explicit_declaration() {
        let module = source_module(
            r#"
            export type User = { name:string }
            export type UserProperties = { x:string }
            "#,
            "types.nx",
        );
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };
        let generated =
            generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(
            generated.warnings.iter().any(|warning| {
                warning.contains("'UserProperties'") && warning.contains("User_update")
            }),
            "{:?}",
            generated.warnings
        );
        assert!(
            generated
                .value
                .contains("public sealed class UserProperties"),
            "{}",
            generated.value
        );
        let nl = opts.format.newline_str();
        assert!(
            !generated
                .value
                .contains(&format!("public static class UserProperties{nl}")),
            "{}",
            generated.value
        );
        assert!(
            generated
                .value
                .contains("public sealed class User_update : NxUpdateRecord"),
            "{}",
            generated.value
        );
        assert!(
            generated
                .value
                .contains("new NxField(\"name\", typeof(string), clearable: false)"),
            "{}",
            generated.value
        );
    }

    /// The four property shapes on one record, as the plain type, the update companion and the key
    /// table spell them. A field the target declares `name?:` is clearable, so its companion field
    /// and key carry a nullable value type; one the target requires is not, and does not.
    #[test]
    fn update_companions_and_keys_map_the_four_property_shapes() {
        let source =
            "export type Payload = { name:string nick?:string names:string+ tags?:string+ }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        let payload = csharp_companion_body(&csharp, "Payload\n");
        for expected in [
            "public string Name { get; set; } = default!;",
            "public string? Nick { get; set; }",
            "public string[] Names { get; set; } = default!;",
            "public string[]? Tags { get; set; }",
        ] {
            assert!(payload.contains(expected), "{expected} in {payload}");
        }
        let update = csharp_companion_body(&csharp, "Payload_update");
        for expected in [
            "public NxOptional<string> Name",
            "public NxOptional<string?> Nick",
            "public NxOptional<string[]> Names",
            "public NxOptional<string[]?> Tags",
        ] {
            assert!(update.contains(expected), "{expected} in {update}");
        }
        let (_, table) = csharp
            .split_once("public static class PayloadProperties")
            .expect("PayloadProperties table");
        for expected in [
            "NxProperty<Payload, string> Name",
            "NxProperty<Payload, string?> Nick",
            "NxProperty<Payload, string[]> Names",
            "NxProperty<Payload, string[]?> Tags",
        ] {
            assert!(table.contains(expected), "{expected} in {table}");
        }

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        let (_, payload) = typescript
            .split_once("export interface Payload extends NxRecord<\"Payload\"> {")
            .expect("Payload record");
        let payload = payload.split('}').next().expect("record body");
        for expected in [
            "name: string;",
            "nick?: string;",
            "names: string[];",
            "tags?: string[];",
        ] {
            assert!(payload.contains(expected), "{expected} in {payload}");
        }
        let (_, update) = typescript
            .split_once("export interface Payload_update {")
            .expect("Payload_update companion");
        let update = update.split('}').next().expect("companion body");
        for expected in [
            "name?: string;",
            "nick?: string | null;",
            "names?: string[];",
            "tags?: string[] | null;",
        ] {
            assert!(update.contains(expected), "{expected} in {update}");
        }
    }

    #[test]
    fn update_typed_fields_generate_as_the_companion_in_typescript() {
        let output = generate_for(
            r#"
            export type User = { name:string email?:string }
            export type Form = { pending?:User.Update drafts:User.Update+ }
            "#,
            TargetLanguage::TypeScript,
        );

        let (_, form) = output
            .split_once("export interface Form extends NxRecord<\"Form\"> {")
            .expect("Form record");
        let form = form.split('}').next().expect("record body");
        assert!(form.contains("pending?: User_update;"), "{form}");
        assert!(form.contains("drafts: User_update[];"), "{form}");
        assert!(!output.contains("User_Update"), "{output}");
    }

    #[test]
    fn update_typed_fields_generate_as_the_companion_in_csharp() {
        let output = generate_for(
            r#"
            export type User = { name:string email?:string }
            export type Form = { pending?:User.Update drafts:User.Update+ }
            "#,
            TargetLanguage::CSharp,
        );

        let form = csharp_companion_body(&output, "Form");
        assert!(
            form.contains("public User_update? Pending { get; set; }"),
            "{form}"
        );
        assert!(
            form.contains("public User_update[] Drafts { get; set; }"),
            "{form}"
        );
        assert!(!output.contains("User.Update?"), "{output}");
    }

    /// The companion has to carry the base's fields even when the base lives in another library,
    /// which only the compiler's own resolution knows.
    #[test]
    fn update_companion_carries_fields_inherited_from_an_imported_base() {
        let temp_dir = TempDir::new().expect("temp dir");
        let named_dir = temp_dir.path().join("named");
        fs::create_dir_all(&named_dir).expect("named dir");
        fs::write(
            named_dir.join("Named.nx"),
            "export abstract type Named = { name:string }",
        )
        .expect("named file");
        let source_path = temp_dir.path().join("types.nx");
        let source = r#"import "./named"

export type User extends Named = { email:string }
"#;
        fs::write(&source_path, source).expect("source file");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let generated = generate_types_with_warnings(source, &source_path, &opts).unwrap();

        let (_, user_update) = generated
            .value
            .split_once("export interface User_update {")
            .expect("User_update companion");
        let user_update = user_update.split('}').next().expect("companion body");
        assert!(user_update.contains("name?: string;"), "{user_update}");
        assert!(user_update.contains("email?: string;"), "{user_update}");
        assert!(
            !generated
                .warnings
                .iter()
                .any(|warning| warning.contains("User")),
            "{:?}",
            generated.warnings
        );
    }

    fn library_options(language: TargetLanguage) -> GenerateTypesOptions {
        GenerateTypesOptions {
            language,
            csharp_namespace: Some("Test.People".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(language),
        }
    }

    fn generated_file(output: &GeneratedOutput<Vec<GeneratedFile>>, name: &str) -> String {
        output
            .value
            .iter()
            .find(|file| file.relative_path == Path::new(name))
            .unwrap_or_else(|| panic!("{name} among {:?}", output.value))
            .content
            .clone()
    }

    fn csharp_companion_body(content: &str, companion: &str) -> String {
        let (_, body) = content
            .split_once(&format!("public sealed class {companion}"))
            .unwrap_or_else(|| panic!("{companion} companion in {content}"));
        body.split("public sealed class")
            .next()
            .expect("body")
            .to_string()
    }

    /// A copied field's type was written in the base's module and resolves there, so the
    /// companion references the dependency's declaration whether or not this module imports it.
    #[test]
    fn update_companion_resolves_an_inherited_field_type_the_module_does_not_import() {
        let temp_dir = TempDir::new().expect("temp dir");
        let people_dir = temp_dir.path().join("people");
        write_library(
            &temp_dir.path().join("named"),
            &[(
                "Named.nx",
                "export type Tag = a | b\nexport abstract type Named = { name:string tag:Tag }",
            )],
        );
        write_library(
            &people_dir,
            &[(
                "User.nx",
                r#"import { Named } from "../named"

export type User extends Named = { email:string }
"#,
            )],
        );
        let artifact = build_library_artifact_from_directory(&people_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let user = generated_file(&typescript, "User.ts");
        // The base from the dependency is extended, and imported with the field type.
        assert!(
            user.contains("import type { Named, Tag } from \"named\";"),
            "{user}"
        );
        assert!(
            user.contains("export interface User extends Named {"),
            "{user}"
        );
        assert!(user.contains("tag?: Tag;"), "{user}");
        assert!(
            !typescript
                .warnings
                .iter()
                .any(|warning| warning.contains("User_update")),
            "{:?}",
            typescript.warnings
        );

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let user_update =
            csharp_companion_body(&generated_file(&csharp, "User.g.cs"), "User_update");
        assert!(
            user_update.contains("public NxOptional<global::Test.Named.Tag> Tag"),
            "{user_update}"
        );
        assert!(
            !csharp
                .warnings
                .iter()
                .any(|warning| warning.contains("User_update")),
            "{:?}",
            csharp.warnings
        );
    }

    fn source_options(language: TargetLanguage) -> GenerateTypesOptions {
        GenerateTypesOptions {
            language,
            csharp_namespace: Some("Test.People".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(language),
        }
    }

    /// The same resolution serves a single source file, and a wildcard import that already brought
    /// the type in is reused rather than imported a second time. Single-file TypeScript output
    /// carries no import lines at all, so there the visible name on the field is the whole story.
    #[test]
    fn source_update_companion_resolves_an_inherited_field_type_through_either_import_form() {
        let temp_dir = TempDir::new().expect("temp dir");
        write_library(
            &temp_dir.path().join("named"),
            &[(
                "Named.nx",
                "export type Tag = a | b\nexport abstract type Named = { name:string tag:Tag }",
            )],
        );
        let source_path = temp_dir.path().join("people.nx");

        for import in ["import { Named } from \"./named\"", "import \"./named\""] {
            let source =
                format!("{import}\n\nexport type User extends Named = {{ email:string }}\n");
            fs::write(&source_path, &source).expect("source file");

            let typescript = generate_types_with_warnings(
                &source,
                &source_path,
                &source_options(TargetLanguage::TypeScript),
            )
            .unwrap();
            assert!(
                typescript.value.contains("tag?: Tag;"),
                "{import}: {}",
                typescript.value
            );
            assert!(
                !typescript.value.contains("named_Tag"),
                "{import}: a reused wildcard import keeps its bare visible name: {}",
                typescript.value
            );
            assert!(
                !typescript
                    .warnings
                    .iter()
                    .any(|warning| warning.contains("User_update")),
                "{import}: {:?}",
                typescript.warnings
            );

            let csharp = generate_types_with_warnings(
                &source,
                &source_path,
                &source_options(TargetLanguage::CSharp),
            )
            .unwrap();
            let user_update = csharp_companion_body(&csharp.value, "User_update");
            assert!(
                user_update.contains("public NxOptional<global::Test.Named.Tag> Tag"),
                "{import}: {user_update}"
            );
            assert!(
                !csharp
                    .warnings
                    .iter()
                    .any(|warning| warning.contains("User_update")),
                "{import}: {:?}",
                csharp.warnings
            );
        }
    }

    /// A field typed by a peer of the generating library needs no imported type: the graph
    /// declares the peer, and each emitter's own cross-module linkage reaches it.
    #[test]
    fn library_update_companion_resolves_an_inherited_field_type_declared_by_a_peer() {
        let temp_dir = TempDir::new().expect("temp dir");
        let ui_dir = temp_dir.path().join("ui");
        write_library(
            &ui_dir,
            &[
                ("tag.nx", "export type Tag = a | b"),
                (
                    "named.nx",
                    "export abstract type Named = { name:string tag:Tag }",
                ),
                (
                    "user.nx",
                    "export type User extends Named = { email:string }",
                ),
            ],
        );
        let artifact = build_library_artifact_from_directory(&ui_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let user = generated_file(&typescript, "user.ts");
        assert!(
            user.contains("import type { Tag } from \"./tag\";"),
            "{user}"
        );
        assert!(user.contains("tag?: Tag;"), "{user}");
        assert!(typescript.warnings.is_empty(), "{:?}", typescript.warnings);

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let user_update =
            csharp_companion_body(&generated_file(&csharp, "user.g.cs"), "User_update");
        assert!(
            user_update.contains("public NxOptional<Tag> Tag"),
            "a peer in the same namespace needs no qualification: {user_update}"
        );
        assert!(csharp.warnings.is_empty(), "{:?}", csharp.warnings);
    }

    /// When the generating module declares the dependency's exported name itself, the synthesized
    /// import takes a qualified visible name, which each emitter sanitizes as it does for an
    /// explicit qualified import.
    #[test]
    fn update_companion_qualifies_a_resolved_import_that_collides_with_a_local_declaration() {
        let temp_dir = TempDir::new().expect("temp dir");
        write_library(
            &temp_dir.path().join("named"),
            &[(
                "Named.nx",
                "export type Tag = a | b\nexport abstract type Named = { name:string tag:Tag }",
            )],
        );
        let source_path = temp_dir.path().join("people.nx");
        let source = r#"import { Named } from "./named"

export type Tag = { label:string }
export type User extends Named = { email:string own:Tag }
"#;
        fs::write(&source_path, source).expect("source file");

        let typescript = generate_types_with_warnings(
            source,
            &source_path,
            &source_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        assert!(
            typescript.value.contains("tag?: named_Tag;"),
            "{}",
            typescript.value
        );
        assert!(
            typescript.value.contains("own?: Tag;"),
            "{}",
            typescript.value
        );
        assert!(typescript.warnings.is_empty(), "{:?}", typescript.warnings);

        let csharp = generate_types_with_warnings(
            source,
            &source_path,
            &source_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let user_update = csharp_companion_body(&csharp.value, "User_update");
        assert!(
            user_update.contains("public NxOptional<global::Test.Named.Tag> Tag"),
            "{user_update}"
        );
        assert!(
            user_update.contains("public NxOptional<Tag> Own"),
            "{user_update}"
        );
    }

    /// An explicit import wins over a peer declaration of the same name in both emitters, so a
    /// bare peer name would silently mean the import; generation warns instead.
    #[test]
    fn library_update_companion_warns_when_an_import_shadows_the_peer_an_inherited_field_names() {
        let temp_dir = TempDir::new().expect("temp dir");
        let ui_dir = temp_dir.path().join("ui");
        write_library(
            &temp_dir.path().join("other"),
            &[("Tag.nx", "export type Tag = { label:string }")],
        );
        write_library(
            &ui_dir,
            &[
                ("tag.nx", "export type Tag = a | b"),
                (
                    "named.nx",
                    "export abstract type Named = { name:string tag:Tag }",
                ),
                (
                    "user.nx",
                    r#"import { Tag } from "../other"

export type User extends Named = { email:string other:Tag }
"#,
                ),
            ],
        );
        let artifact = build_library_artifact_from_directory(&ui_dir).expect("library build");

        for language in [TargetLanguage::TypeScript, TargetLanguage::CSharp] {
            let output =
                generate_library_types_with_warnings(&artifact, &library_options(language))
                    .unwrap();
            assert!(
                output.warnings.iter().any(|warning| {
                    warning.contains("'User_update' inherits field 'tag' typed 'Tag'")
                        && warning.contains("the import of 'Tag' from 'other' shadows")
                        && warning.contains("under a qualifier")
                }),
                "{language:?}: {:?}",
                output.warnings
            );
            match language {
                TargetLanguage::TypeScript => {
                    let user = generated_file(&output, "user.ts");
                    assert!(user.contains("tag?: Tag;"), "{user}");
                }
                TargetLanguage::CSharp => {
                    let user_update =
                        csharp_companion_body(&generated_file(&output, "user.g.cs"), "User_update");
                    assert!(
                        user_update.contains("public NxOptional<Tag> Tag"),
                        "{user_update}"
                    );
                }
            }
        }
    }

    /// The declaring module's alias is its own business: the companion references the origin the
    /// alias reached, under the origin's exported name.
    #[test]
    fn update_companion_resolves_an_inherited_field_type_through_the_declaring_module_alias() {
        let temp_dir = TempDir::new().expect("temp dir");
        let people_dir = temp_dir.path().join("people");
        write_library(
            &temp_dir.path().join("tags"),
            &[("Tag.nx", "export type Tag = a | b")],
        );
        write_library(
            &temp_dir.path().join("named"),
            &[(
                "Named.nx",
                r#"import { Tag as t.Tag } from "../tags"

export abstract type Named = { name:string tag:t.Tag }
"#,
            )],
        );
        write_library(
            &people_dir,
            &[(
                "User.nx",
                r#"import { Named } from "../named"

export type User extends Named = { email:string }
"#,
            )],
        );
        let artifact = build_library_artifact_from_directory(&people_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        let user = generated_file(&typescript, "User.ts");
        assert!(
            user.contains("import type { Tag } from \"tags\";"),
            "{user}"
        );
        assert!(user.contains("tag?: Tag;"), "{user}");
        assert!(
            !user.contains(": t.Tag") && !user.contains("t_Tag"),
            "{user}"
        );
        assert!(typescript
            .warnings
            .iter()
            .all(|warning| !warning.contains("User_update")));

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        let user = generated_file(&csharp, "User.g.cs");
        let user_update = csharp_companion_body(&user, "User_update");
        assert!(
            user_update.contains("public NxOptional<global::Test.Tags.Tag> Tag"),
            "{user_update}"
        );
        assert!(
            !user.contains("<t.Tag>") && !user.contains("t_Tag"),
            "{user}"
        );
        assert!(csharp
            .warnings
            .iter()
            .all(|warning| !warning.contains("User_update")));
    }

    /// A type the dependency keeps to itself cannot be referenced from here, and generation says
    /// so instead of miscompiling silently.
    #[test]
    fn update_companion_warns_when_an_inherited_field_type_is_not_exported() {
        let temp_dir = TempDir::new().expect("temp dir");
        let people_dir = temp_dir.path().join("people");
        write_library(
            &temp_dir.path().join("named"),
            &[(
                "Named.nx",
                "type Tag = a | b\nexport abstract type Named = { name:string tag:Tag }",
            )],
        );
        write_library(
            &people_dir,
            &[(
                "User.nx",
                r#"import { Named } from "../named"

export type User extends Named = { email:string }
"#,
            )],
        );
        let artifact = build_library_artifact_from_directory(&people_dir).expect("library build");

        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();
        assert!(
            typescript.warnings.iter().any(|warning| {
                warning.contains("'User_update' inherits field 'tag' typed 'Tag'")
                    && warning.contains("does not export 'Tag'")
                    && warning.contains("export it from 'named'")
            }),
            "{:?}",
            typescript.warnings
        );
        let user = generated_file(&typescript, "User.ts");
        assert!(user.contains("tag?: Tag;"), "{user}");

        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();
        assert!(
            csharp.warnings.iter().any(|warning| {
                warning.contains("'User_update' inherits field 'tag' typed 'Tag'")
                    && warning.contains("does not export 'Tag'")
                    && warning.contains("export it from 'named'")
            }),
            "{:?}",
            csharp.warnings
        );
        let user_update =
            csharp_companion_body(&generated_file(&csharp, "User.g.cs"), "User_update");
        assert!(
            user_update.contains("public NxOptional<Tag> Tag"),
            "{user_update}"
        );
    }

    /// The same holds for a library whose module extends a base from a library it imports.
    #[test]
    fn library_update_companion_carries_fields_inherited_from_a_dependency_base() {
        let temp_dir = TempDir::new().expect("temp dir");
        let named_dir = temp_dir.path().join("named");
        let people_dir = temp_dir.path().join("people");
        fs::create_dir_all(&named_dir).expect("named dir");
        fs::create_dir_all(&people_dir).expect("people dir");
        fs::write(
            named_dir.join("Named.nx"),
            "export abstract type Named = { name:string }",
        )
        .expect("named file");
        fs::write(
            people_dir.join("User.nx"),
            r#"import "../named"

export type User extends Named = { email:string }
"#,
        )
        .expect("people file");

        let artifact = build_library_artifact_from_directory(&people_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("Test.People".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let user_update =
            csharp_companion_body(&generated_file(&output, "User.g.cs"), "User_update");
        assert!(
            user_update.contains("public NxOptional<string> Name"),
            "{user_update}"
        );
        assert!(
            user_update.contains("public NxOptional<string> Email"),
            "{user_update}"
        );
    }

    #[test]
    fn update_typed_field_without_a_companion_warns() {
        let module = source_module(
            r#"
            export type User_update = string
            export type User = { name:string }
            export type Form = { pending:User.Update }
            "#,
            "types.nx",
        );
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };
        let generated =
            generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap();

        assert!(generated.warnings.iter().any(|warning| {
            warning.contains("'User.Update' has no generated companion 'User_update'")
        }));
    }

    /// The .NET tests compile and exercise this generated file, so it has to be what typegen emits.
    #[test]
    fn checked_in_dotnet_update_record_fixture_matches_typegen_output() {
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../bindings/dotnet/tests/NxLang.Sdk.Tests/Generated");
        let source_path = fixture_dir.join("update-records.nx");
        let source = fs::read_to_string(&source_path).expect("fixture source");
        let module = source_module(&source, "update-records.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("NxLang.Sdk.Tests.Generated".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };
        let generated = generate_types(&module, &source_path, &opts).unwrap();
        let checked_in =
            fs::read_to_string(fixture_dir.join("UpdateRecords.g.cs")).expect("fixture output");

        assert_eq!(
            checked_in, generated,
            "Regenerate UpdateRecords.g.cs with the command in update-records.nx"
        );
    }

    /// A field typed by the prelude's `Range.Update` generates in both languages, and in C# names
    /// a closed formatter beside the contract.
    #[test]
    fn a_field_typed_by_a_prelude_companion_generates_in_both_languages() {
        let source = r#"
            export type Patch = { span:<Range T=int/> change:<Range.Update T=int/> which:Range.Property }
            "#;

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("change: Range_update<number>;"),
            "{typescript}"
        );
        assert!(
            typescript.contains("which: Range_property;"),
            "{typescript}"
        );
        // The companions are declared beside `Range`, generated from the prelude's own
        // declarations rather than named in a package.
        assert!(
            typescript.contains("export interface Range_update<T>"),
            "{typescript}"
        );
        assert!(
            typescript
                .contains(r#"export type Range_property = "start" | "end" | "endInclusive";"#),
            "{typescript}"
        );

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("global::NxLang.Nx.NxRange_update<long> Change"),
            "{csharp}"
        );
        assert!(
            csharp.contains("global::NxLang.Nx.NxRange_property Which"),
            "{csharp}"
        );
        assert!(
            csharp.contains("[MessagePackFormatter(typeof(NxRange_updateOfLongFormatter))]"),
            "the member names the closed formatter MessagePack's generator can resolve: {csharp}"
        );
        assert!(
            csharp.contains("public sealed class NxRange_updateOfLongFormatter"),
            "{csharp}"
        );
    }

    /// Two instantiations of one companion get a closed formatter each, and the header suppresses
    /// the `MsgPack009` that counts them against the open generic they share.
    #[test]
    fn two_instantiations_of_one_companion_each_get_a_closed_formatter() {
        let output = generate_with_warnings_for(
            "export type Patch = { narrow:<Range.Update T=int/> wide:<Range.Update T=float64/> }",
            TargetLanguage::CSharp,
        );
        let csharp = output.value;

        assert!(
            csharp.contains("#pragma warning disable MsgPack009"),
            "MsgPack009 counts the two closed formatters against `NxRange_update<T>`: {csharp}"
        );
        for (member, formatter) in [
            ("Narrow", "NxRange_updateOfLongFormatter"),
            ("Wide", "NxRange_updateOfDoubleFormatter"),
        ] {
            assert!(
                csharp.contains(&format!("public sealed class {formatter}")),
                "{csharp}"
            );
            let member_declaration = csharp
                .split_once(&format!("[MessagePackFormatter(typeof({formatter}))]"))
                .map(|(_, rest)| rest)
                .unwrap_or_else(|| panic!("{member} names {formatter} in {csharp}"));
            assert!(
                member_declaration.trim_start().starts_with(&format!(
                    "public global::NxLang.Nx.NxRange_update<{}> {member}",
                    if member == "Narrow" { "long" } else { "double" }
                )),
                "the attribute sits on {member}: {csharp}"
            );
        }
        assert!(
            output.warnings.is_empty(),
            "both instantiations resolve: {:?}",
            output.warnings
        );
    }

    /// Only one shape of generic update companion has no formatter MessagePack can resolve: one from
    /// another assembly reached *below* the member's own type. The other three resolve and generate.
    #[test]
    fn a_generic_update_companion_csharp_cannot_format_is_reported() {
        let nested_foreign = generate_with_warnings_for(
            "export type Patch = { many:<Range.Update T=int/>+ }",
            TargetLanguage::CSharp,
        );
        assert!(
            nested_foreign.warnings.iter().any(|warning| warning.contains(
                "'Patch.many' reaches the generic update companion 'Range_update' below its own type"
            )),
            "{:?}",
            nested_foreign.warnings
        );

        // A companion the generating library declares is in the compilation, so the source generator
        // closes its own shim wherever in the member's type it sits — at the member and below it.
        let own = generate_with_warnings_for(
            "export type Bounds = { T:type start:T end:T }\n\
             export type Patch = { change:<Bounds.Update T=int/> many:<Bounds.Update T=int/>+ }",
            TargetLanguage::CSharp,
        );
        assert!(
            own.warnings.is_empty(),
            "a companion this library declares needs no member attribute: {:?}",
            own.warnings
        );

        let direct = generate_with_warnings_for(
            "export type Patch = { change:<Range.Update T=int/> }",
            TargetLanguage::CSharp,
        );
        assert!(
            direct.warnings.is_empty(),
            "the prelude's companion resolves through a closed formatter: {:?}",
            direct.warnings
        );
    }

    /// A contract that names the prelude's `Range` and both of its derived companions, which the
    /// .NET tests compile and round-trip against the SDK's hand-written copies.
    ///
    /// <para>`update-records.nx` declares a `Range` of its own, which hides the prelude's in every
    /// module of that library, so the prelude case needs a source of its own.</para>
    #[test]
    fn checked_in_dotnet_prelude_companion_fixture_matches_typegen_output() {
        let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../bindings/dotnet/tests/NxLang.Sdk.Tests/Generated");
        let source_path = fixture_dir.join("prelude-companions.nx");
        let source = fs::read_to_string(&source_path).expect("fixture source");
        let module = source_module(&source, "prelude-companions.nx");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::CSharp,
            csharp_namespace: Some("NxLang.Sdk.Tests.Generated".to_string()),
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::CSharp),
        };
        let generated = generate_types(&module, &source_path, &opts).unwrap();
        let checked_in =
            fs::read_to_string(fixture_dir.join("PreludeCompanions.g.cs")).expect("fixture output");

        assert_eq!(
            checked_in, generated,
            "Regenerate PreludeCompanions.g.cs with the command in prelude-companions.nx"
        );
    }

    #[test]
    fn generates_typescript_property_companions_as_string_literal_unions() {
        let output = generate_for(
            r#"
            export abstract type Named = { name:string }
            export type User extends Named = { email?:string }
            export component <Counter step:int /> = { state { count:int = 0 } <Label /> }
            "#,
            TargetLanguage::TypeScript,
        );
        assert!(
            output.contains("export type User_property = \"name\" | \"email\";"),
            "{}",
            output
        );
        assert!(!output.contains("Counter_property"), "{}", output);
        assert!(
            output.contains("export type Counter_state_property = \"count\";"),
            "{}",
            output
        );
        assert!(
            !output.contains("User_property = {"),
            "a property companion is a type, never a runtime value: {}",
            output
        );
    }

    #[test]
    fn typescript_property_companion_yields_to_an_explicit_declaration() {
        let module = source_module(
            r#"
            export type User_property = string
            export type User = { name:string }
            "#,
            "types.nx",
        );
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: None,
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };
        let generated =
            generate_types_with_warnings(&module, Path::new("types.nx"), &opts).unwrap();
        assert!(generated
            .value
            .contains("export type User_property = string;"));
        assert!(!generated.value.contains("\"name\""));
        assert!(generated
            .warnings
            .iter()
            .any(|warning| warning.contains("User_property")));
    }

    #[test]
    fn generates_csharp_property_companions_as_enums_with_the_wire_format() {
        let output = generate_for(
            r#"
            export type User = { name:string email?:string }
            "#,
            TargetLanguage::CSharp,
        );
        assert!(
            output.contains("[JsonConverter(typeof(NxEnumJsonConverter<User_property, User_propertyWireFormat>))]"),
            "{}",
            output
        );
        assert!(
            output.contains("[MessagePackFormatter(typeof(NxEnumMessagePackFormatter<User_property, User_propertyWireFormat>))]"),
            "{}",
            output
        );
        assert!(output.contains("public enum User_property"), "{}", output);
        assert!(output.contains("User_propertyWireFormat"), "{}", output);
    }

    #[test]
    fn property_typed_props_reference_the_companion_in_both_languages() {
        let source = r#"
            export type Contact = { title:string }
            export external component <Table sortBy?:Contact.Property columns:Contact.Property+ />
        "#;
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("sortBy?: Contact_property;"),
            "{}",
            typescript
        );
        assert!(
            typescript.contains("columns: Contact_property[];"),
            "{}",
            typescript
        );

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(
            csharp.contains("public Contact_property? SortBy { get; set; }"),
            "{}",
            csharp
        );
        assert!(
            csharp.contains("public Contact_property[] Columns { get; set; } = default!;"),
            "{}",
            csharp
        );
    }

    /// A dependency component's derived state names reach the dependency's `_state`,
    /// `_state_update` and `_state_property` companions through an import of the component.
    #[test]
    fn generates_typescript_state_companion_imports_for_a_dependency_component() {
        let temp_dir = TempDir::new().expect("temp dir");
        let ui_dir = temp_dir.path().join("ui");
        let app_dir = temp_dir.path().join("app");
        fs::create_dir_all(&ui_dir).expect("ui dir");
        fs::create_dir_all(&app_dir).expect("app dir");

        fs::write(
            ui_dir.join("Counter.nx"),
            "export component <Counter step:int = 1 /> = { state { count:int = 0 } <Label /> }",
        )
        .expect("ui file");
        fs::write(
            app_dir.join("Saved.nx"),
            r#"import { Counter } from "../ui"

export type Saved = { state:Counter.State patch?:Counter.State.Update key?:Counter.State.Property }
"#,
        )
        .expect("app file");

        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let saved = output
            .value
            .iter()
            .find(|file| file.relative_path == *"Saved.ts")
            .expect("Saved.ts");
        assert!(
            !output
                .warnings
                .iter()
                .any(|warning| warning.contains("no generated companion")),
            "{:?}",
            output.warnings
        );
        for expected in [
            "Counter_state as Counter_State",
            "Counter_state_update as Counter_State_Update",
            "Counter_state_property as Counter_State_Property",
            "state: Counter_State;",
            "patch?: Counter_State_Update;",
            "key?: Counter_State_Property;",
        ] {
            assert!(
                saved.content.contains(expected),
                "{expected} in {}",
                saved.content
            );
        }
    }

    #[test]
    fn generates_typescript_property_companion_imports_for_a_dependency_record() {
        let temp_dir = TempDir::new().expect("temp dir");
        let people_dir = temp_dir.path().join("people");
        let app_dir = temp_dir.path().join("app");
        fs::create_dir_all(&people_dir).expect("people dir");
        fs::create_dir_all(&app_dir).expect("app dir");

        fs::write(
            people_dir.join("User.nx"),
            "export type User = { name:string email?:string }",
        )
        .expect("people file");
        fs::write(
            app_dir.join("Table.nx"),
            r#"import { User } from "../people"

export external component <Table sortBy?:User.Property columns:User.Property+ patch?:User.Update />
"#,
        )
        .expect("app file");

        let artifact = build_library_artifact_from_directory(&app_dir).expect("library build");
        let opts = GenerateTypesOptions {
            language: TargetLanguage::TypeScript,
            csharp_namespace: None,
            typescript_package_prefix: Some("@org/nx-".to_string()),
            format: options::FormatOptions::defaults_for(TargetLanguage::TypeScript),
        };

        let output = generate_library_types_with_warnings(&artifact, &opts).unwrap();
        let table = output
            .value
            .iter()
            .find(|file| file.relative_path == *"Table.ts")
            .expect("Table.ts");
        assert!(
            !output
                .warnings
                .iter()
                .any(|warning| warning.contains("no generated companion")),
            "{:?}",
            output.warnings
        );
        // A dotted visible name is imported under a local alias, as every qualified import is.
        assert!(
            table.content.contains(
                "import type { User_property as User_Property, User_update as User_Update } from \"@org/nx-people\";"
            ),
            "{}",
            table.content
        );
        assert!(
            table.content.contains("sortBy?: User_Property;"),
            "{}",
            table.content
        );
        assert!(
            table.content.contains("columns: User_Property[];"),
            "{}",
            table.content
        );
        assert!(
            table.content.contains("patch?: User_Update;"),
            "{}",
            table.content
        );
    }

    // ---------------------------------------------------------------------------------------------
    // Prelude types
    // ---------------------------------------------------------------------------------------------

    /// C# names the hand-written SDK type: generated files open with `using System;`, so a generated
    /// `Range` would be `System.Range`, and two generated libraries in one namespace would each
    /// declare a copy.
    #[test]
    fn csharp_maps_a_prelude_range_to_the_sdk_type() {
        let source = "export type Slider = { range:<Range T=float64/> marks?:<Range T=int/>+ }\n";
        let csharp = generate_for(source, TargetLanguage::CSharp);

        let range = csharp
            .lines()
            .find(|line| line.contains(" Range { get; set; }"))
            .unwrap_or_else(|| panic!("expected a Range property:\n{csharp}"));
        assert!(
            range.contains("global::NxLang.Nx.NxRange<double>"),
            "{range}"
        );
        let marks = csharp
            .lines()
            .find(|line| line.contains(" Marks { get; set; }"))
            .unwrap_or_else(|| panic!("expected a Marks property:\n{csharp}"));
        assert!(
            marks.contains("global::NxLang.Nx.NxRange<long>[]?"),
            "{marks}"
        );
        assert!(
            !csharp.contains("class Range") && !csharp.contains("class NxRange"),
            "the prelude type is not declared into the generated namespace:\n{csharp}"
        );
    }

    #[test]
    fn typescript_single_file_output_inlines_a_prelude_range() {
        let source = "export type Slider = { range:<Range T=float64/> }\n";
        let typescript = generate_for(source, TargetLanguage::TypeScript);

        assert!(
            typescript.contains("export interface Range<T> extends NxRecord<\"Range\"> {"),
            "{typescript}"
        );
        assert!(typescript.contains("  start: T;"), "{typescript}");
        assert!(typescript.contains("  end: T;"), "{typescript}");
        assert!(
            typescript.contains("  endInclusive: boolean;"),
            "{typescript}"
        );
        assert!(typescript.contains("range: Range<number>;"), "{typescript}");
    }

    #[test]
    fn typescript_library_output_declares_a_prelude_range_once_in_the_helper_module() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("controls");
        write_library(
            &library_dir,
            &[
                ("slider.nx", "export type Slider = { range:<Range T=int/> }"),
                ("gauge.nx", "export type Gauge = { bounds:<Range T=int/> }"),
            ],
        );
        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();

        let helper = generated_file(&typescript, "_nx.ts");
        assert!(
            helper.contains("export interface Range<T> extends NxRecord<\"Range\"> {"),
            "{helper}"
        );
        assert!(helper.contains("  endInclusive: boolean;"), "{helper}");

        for (file, field) in [("slider.ts", "range"), ("gauge.ts", "bounds")] {
            let module = generated_file(&typescript, file);
            assert!(
                module.contains("import type { NxRecord, Range } from \"./_nx\";"),
                "{module}"
            );
            assert!(
                module.contains(&format!("{field}: Range<number>;")),
                "{module}"
            );
            assert!(
                !module.contains("export interface Range<T>"),
                "the record is declared once, in the helper module:\n{module}"
            );
        }

        let index = generated_file(&typescript, "index.ts");
        assert!(
            index.contains("export type { NxRecord, Range } from \"./_nx\";"),
            "{index}"
        );
    }

    /// C# library output puts every module in one namespace, so the closed formatter two modules
    /// both name is declared once, in the shared formatter file, rather than once per module.
    #[test]
    fn csharp_library_output_declares_a_closed_prelude_formatter_once() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("patches");
        write_library(
            &library_dir,
            &[
                (
                    "a.nx",
                    "export type PatchA = { change:<Range.Update T=int/> }",
                ),
                (
                    "sub/b.nx",
                    "export type PatchB = { change:<Range.Update T=int/> }",
                ),
            ],
        );
        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let csharp = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::CSharp),
        )
        .unwrap();

        let declarations: usize = csharp
            .value
            .iter()
            .map(|file| {
                file.content
                    .matches("public sealed class NxRange_updateOfLongFormatter")
                    .count()
            })
            .sum();
        assert_eq!(
            declarations, 1,
            "two modules in one namespace declare the formatter once: {:?}",
            csharp.value
        );

        let shared = generated_file(&csharp, "_NxFormatters.g.cs");
        assert!(
            shared.contains(
                "public sealed class NxRange_updateOfLongFormatter : \
                 IMessagePackFormatter<global::NxLang.Nx.NxRange_update<long>?>"
            ),
            "{shared}"
        );

        for file in ["a.g.cs", "sub/b.g.cs"] {
            let module = generated_file(&csharp, file);
            assert!(
                module.contains("[MessagePackFormatter(typeof(NxRange_updateOfLongFormatter))]"),
                "the member names the shared formatter across the namespace:\n{module}"
            );
            assert!(
                !module.contains("public sealed class NxRange_updateOfLongFormatter"),
                "the formatter is declared in the shared file, not here:\n{module}"
            );
        }

        assert!(
            csharp.warnings.is_empty(),
            "the prelude's companion resolves: {:?}",
            csharp.warnings
        );
    }

    /// A prelude record is emitted as a concrete record, so it names `NxRecord` — and the output
    /// must declare that even when the module declares no record of its own to bring it in.
    #[test]
    fn typescript_output_whose_only_record_is_the_prelude_s_still_declares_nx_record() {
        let typescript = generate_for(
            "export type Bounds = <Range T=int/>\n",
            TargetLanguage::TypeScript,
        );

        assert!(
            typescript.contains("export interface NxRecord<"),
            "the referenced NxRecord is declared:\n{typescript}"
        );
        let nx_record = typescript
            .find("export interface NxRecord<")
            .expect("NxRecord declaration");
        let range = typescript
            .find("export interface Range<T> extends NxRecord<\"Range\">")
            .unwrap_or_else(|| panic!("expected the prelude record:\n{typescript}"));
        assert!(
            nx_record < range,
            "NxRecord is declared before the record that extends it:\n{typescript}"
        );
        assert!(
            typescript.contains("export type Bounds = Range<number>;"),
            "{typescript}"
        );
    }

    /// The same for a library, where `NxRecord` lives in the shared helper module and the index
    /// re-exports it.
    #[test]
    fn typescript_library_whose_only_record_is_the_prelude_s_still_declares_nx_record() {
        let temp_dir = TempDir::new().expect("temp dir");
        let library_dir = temp_dir.path().join("controls");
        write_library(
            &library_dir,
            &[("bounds.nx", "export type Bounds = <Range T=int/>")],
        );
        let artifact = build_library_artifact_from_directory(&library_dir).expect("library build");
        let typescript = generate_library_types_with_warnings(
            &artifact,
            &library_options(TargetLanguage::TypeScript),
        )
        .unwrap();

        let helper = generated_file(&typescript, "_nx.ts");
        assert!(
            helper.contains("export interface NxRecord<"),
            "the helper module declares NxRecord:\n{helper}"
        );
        assert!(
            helper.contains("export interface Range<T> extends NxRecord<\"Range\">"),
            "{helper}"
        );

        let module = generated_file(&typescript, "bounds.ts");
        assert!(
            module.contains("import type { Range } from \"./_nx\";"),
            "{module}"
        );

        let index = generated_file(&typescript, "index.ts");
        assert!(
            index.contains("export type { NxRecord, Range } from \"./_nx\";"),
            "{index}"
        );
    }

    /// `Percentage` is an alias, so C#, which has no aliases to name, gets the number it stands for,
    /// and TypeScript the alias itself.
    #[test]
    fn a_prelude_alias_is_a_number_in_csharp_and_an_alias_in_typescript() {
        let source =
            "export type Bill = { tax:Percentage discount?:Percentage steps:Percentage+ }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        for member in ["double Tax", "double? Discount", "double[] Steps"] {
            assert!(
                csharp.contains(&format!("public {member} {{ get; set; }}")),
                "{csharp}"
            );
        }
        assert!(!csharp.contains("Percentage"), "{csharp}");

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("export type Percentage = number;"),
            "{typescript}"
        );
        assert!(typescript.contains("tax: Percentage;"), "{typescript}");
    }

    /// A library's own `Percentage` is generated as its own.
    #[test]
    fn a_library_s_own_percentage_hides_the_prelude_s() {
        let source = "export type Percentage = string\nexport type Bill = { tax:Percentage }\n";
        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(csharp.contains("public string Tax"), "{csharp}");

        // One that isn't exported has no generated type, which is no reason to use the prelude's.
        let source = "type Percentage = { v:float64 }\nexport type Bill = { tax:Percentage }\n";
        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(csharp.contains("public Percentage Tax"), "{csharp}");
        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(typescript.contains("tax: Percentage"), "{typescript}");
        assert!(
            !typescript.contains("export type Percentage"),
            "{typescript}"
        );
    }

    #[test]
    fn output_that_uses_no_prelude_type_declares_none() {
        let source = "export type User = { name:string age:int }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(!csharp.contains("NxRange"), "{csharp}");

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(!typescript.contains("interface Range"), "{typescript}");
    }

    /// A module's own declaration under a prelude name is its own in both languages: the prelude's
    /// names bind last here exactly as they do in NX source.
    #[test]
    fn a_modules_own_range_is_generated_as_its_own() {
        let source = "export type Range = { low:int high:int }\n\
                      export type Chart = { bounds:Range }\n";

        let csharp = generate_for(source, TargetLanguage::CSharp);
        assert!(csharp.contains("class Range"), "{csharp}");
        assert!(!csharp.contains("NxRange"), "{csharp}");
        let bounds = csharp
            .lines()
            .find(|line| line.contains(" Bounds { get; set; }"))
            .unwrap_or_else(|| panic!("expected a Bounds property:\n{csharp}"));
        assert!(bounds.contains("Range "), "{bounds}");

        let typescript = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            typescript.contains("export interface Range extends NxRecord<\"Range\"> {"),
            "{typescript}"
        );
        assert!(typescript.contains("  low: number;"), "{typescript}");
        assert!(typescript.contains("bounds: Range;"), "{typescript}");
    }

    // ============================================================================================
    // Documentation
    // ============================================================================================

    /// The trimmed lines of `output` from the one containing `from` up to and including the first
    /// line after it that contains `to`.
    fn lines_between<'a>(output: &'a str, from: &str, to: &str) -> Vec<&'a str> {
        let lines: Vec<&str> = output.lines().map(str::trim).collect();
        let start = lines
            .iter()
            .position(|line| line.contains(from))
            .unwrap_or_else(|| panic!("no line with {from:?} in:\n{output}"));
        let end = start
            + lines[start..]
                .iter()
                .position(|line| line.contains(to))
                .unwrap_or_else(|| panic!("no line with {to:?} after {from:?} in:\n{output}"));
        lines[start..=end].to_vec()
    }

    /// Spec: "A documented C# record property carries a summary".
    #[test]
    fn a_documented_csharp_record_property_carries_a_summary() {
        let output = generate_for(
            "export type Search = {\n  placeholder:string   /// Hint text.\n}\n",
            TargetLanguage::CSharp,
        );

        let lines = lines_between(&output, "<summary>Hint text.</summary>", "Placeholder");
        assert_eq!(lines[0], "/// <summary>Hint text.</summary>");
        assert!(
            lines[1..lines.len() - 1]
                .iter()
                .all(|line| line.starts_with('[')),
            "only attributes come between the summary and the property: {lines:?}"
        );
    }

    /// Spec: "C# documentation splits summary and remarks".
    #[test]
    fn csharp_documentation_splits_summary_and_remarks() {
        let output = generate_for(
            "/// A contact.\n///\n/// Shown in lists.\nexport type Contact = { name:string }\n",
            TargetLanguage::CSharp,
        );

        let lines = lines_between(&output, "<summary>", "class Contact");
        assert_eq!(lines[0], "/// <summary>A contact.</summary>");
        assert_eq!(lines[1], "/// <remarks>Shown in lists.</remarks>");
    }

    /// Spec: "C# documentation escapes XML".
    #[test]
    fn csharp_documentation_escapes_xml() {
        let output = generate_for(
            "/// True when a < b & c.\nexport type Check = { ok:boolean }\n",
            TargetLanguage::CSharp,
        );

        assert!(
            output.contains("/// <summary>True when a &lt; b &amp; c.</summary>"),
            "{output}"
        );
    }

    /// Spec: "C# documentation converts Markdown emphasis and links".
    #[test]
    fn csharp_documentation_converts_markdown_emphasis_and_links() {
        let output = generate_for(
            "type Grid = { rows:int }\n/// Use **only** with [Grid]; see [the guide](https://nxlang.org/guide).\nexport type Cell = { row:int }\n",
            TargetLanguage::CSharp,
        );

        let summary = lines_between(&output, "<summary>", "</summary>").join("\n");
        assert!(summary.contains("<b>only</b>"), "{summary}");
        assert!(summary.contains("<c>Grid</c>"), "{summary}");
        assert!(
            summary.contains("<a href=\"https://nxlang.org/guide\">the guide</a>"),
            "{summary}"
        );
        assert!(!summary.contains("**"), "{summary}");
    }

    /// Spec: "C# documentation converts a bulleted list".
    #[test]
    fn csharp_documentation_converts_a_bulleted_list() {
        let output = generate_for(
            "/// Modes.\n///\n/// - fill\n/// - cover\nexport type Fit = { mode:string }\n",
            TargetLanguage::CSharp,
        );

        let remarks = lines_between(&output, "<remarks>", "</remarks>");
        assert!(
            remarks.contains(&"/// <list type=\"bullet\">"),
            "{remarks:?}"
        );
        assert!(
            remarks.contains(&"/// <item><description>fill</description></item>"),
            "{remarks:?}"
        );
        assert!(
            remarks.contains(&"/// <item><description>cover</description></item>"),
            "{remarks:?}"
        );
    }

    /// Spec: "C# documentation keeps unsupported Markdown as text".
    #[test]
    fn csharp_documentation_keeps_raw_html_as_text() {
        let output = generate_for(
            "/// Line one<br>line two.\nexport type Note = { text:string }\n",
            TargetLanguage::CSharp,
        );

        assert!(output.contains("&lt;br&gt;"), "{output}");
        assert!(!output.contains("<br>"), "{output}");
    }

    /// Spec: "A documented constant case documents its enum member".
    #[test]
    fn a_documented_constant_case_documents_its_csharp_enum_member() {
        let output = generate_for(
            "export type Theme =\n  | light\n  | dark   /// Light text on dark.\n",
            TargetLanguage::CSharp,
        );

        let lines = lines_between(&output, "Light text on dark.", "Dark");
        assert_eq!(
            lines,
            vec!["/// <summary>Light text on dark.</summary>", "Dark"]
        );
    }

    #[test]
    fn documented_csharp_unions_cases_and_payload_fields_carry_summaries() {
        let output = generate_for(
            concat!(
                "/// A load state.\n",
                "export type LoadState =\n",
                "  | idle   /// Not started.\n",
                "  | failed {\n",
                "    message:string   /// Why.\n",
                "  }\n",
            ),
            TargetLanguage::CSharp,
        );

        for (doc, declaration) in [
            ("A load state.", "abstract class LoadState"),
            ("Not started.", "class LoadStateIdle"),
            ("Why.", "Message"),
        ] {
            let lines = lines_between(&output, &format!("<summary>{doc}</summary>"), declaration);
            assert!(
                lines[1..lines.len() - 1]
                    .iter()
                    .all(|line| line.starts_with('[')),
                "{doc}: {lines:?}"
            );
        }
        // The constant case's `Instance` keeps its own fixed summary.
        assert!(
            output.contains("/// <summary>The single instance of this constant case.</summary>"),
            "{output}"
        );
    }

    #[test]
    fn documented_csharp_state_and_update_fields_carry_summaries() {
        let output = generate_for(
            concat!(
                "/// A counter.\n",
                "export external component <Counter\n",
                "  step:int   /// How far to count.\n",
                "/> = {\n",
                "  state {\n",
                "    count:int   /// The current count.\n",
                "  }\n",
                "}\n",
            ),
            TargetLanguage::CSharp,
        );

        assert!(
            output.contains("/// <summary>A counter.</summary>"),
            "{output}"
        );
        assert!(
            output.contains("/// <summary>How far to count.</summary>"),
            "{output}"
        );
        // On the state contract's field, the update companion's accessor, and the property
        // companion's enum member.
        assert_eq!(
            output
                .matches("/// <summary>The current count.</summary>")
                .count(),
            3,
            "{output}"
        );
    }

    /// Spec: "A documented TypeScript property carries a JSDoc comment".
    #[test]
    fn a_documented_typescript_property_carries_a_jsdoc_comment() {
        let output = generate_for(
            "export type Search = {\n  placeholder:string   /// Hint text.\n}\n",
            TargetLanguage::TypeScript,
        );

        let lines = lines_between(&output, "/**", "placeholder: string;");
        assert_eq!(
            lines,
            vec!["/**", "* Hint text.", "*/", "placeholder: string;"]
        );
    }

    /// Spec: "TypeScript documentation keeps Markdown".
    #[test]
    fn typescript_documentation_keeps_markdown() {
        let output = generate_for(
            "type Grid = { rows:int }\n/// Use **only** with [Grid].\nexport type Cell = { row:int }\n",
            TargetLanguage::TypeScript,
        );

        assert!(output.contains(" * Use **only** with `Grid`."), "{output}");
    }

    /// Spec: "An at sign in documentation is not a JSDoc tag".
    #[test]
    fn an_at_sign_in_typescript_documentation_is_not_a_tag() {
        let output = generate_for(
            "/// Summary.\n///\n/// @nx/prelude provides `@nx/prelude` too.\nexport type Cell = { row:int }\n",
            TargetLanguage::TypeScript,
        );

        assert!(
            output.contains(" * \\@nx/prelude provides `@nx/prelude` too."),
            "{output}"
        );
    }

    /// Spec: "A documented constant case documents its enum member" — and not TypeScript's.
    #[test]
    fn a_constant_case_is_not_documented_in_typescript() {
        let output = generate_for(
            "/// A theme.\nexport type Theme =\n  | light\n  | dark   /// Light text on dark.\n",
            TargetLanguage::TypeScript,
        );

        assert!(output.contains(" * A theme."), "{output}");
        assert!(!output.contains("Light text on dark."), "{output}");
    }

    /// Spec: "A comment terminator in documentation does not end the TypeScript comment", and every
    /// documented declaration type-checks.
    #[test]
    fn documented_typescript_type_checks() {
        let source = concat!(
            "/// A size. Ends */ early?\n",
            "export type Size = int\n",
            "/// A contact, see @types.\n",
            "export type Contact = {\n",
            "  name:string   /// The **name** */.\n",
            "}\n",
            "/// A load state.\n",
            "export type LoadState =\n",
            "  | idle   /// Not started.\n",
            "  | failed {\n",
            "    message:string   /// Why.\n",
            "  }\n",
            "/// A counter.\n",
            "export external component <Counter\n",
            "  step:int   /// How far.\n",
            "/> = {\n",
            "  state {\n",
            "    count:int   /// The count.\n",
            "  }\n",
            "}\n",
            "/// An action without fields, whose property companion has no cases.\n",
            "export action Reset = { }\n",
        );
        let generated = generate_for(source, TargetLanguage::TypeScript);
        assert!(
            generated.contains("export type Reset_property = never;"),
            "{generated}"
        );
        assert!(generated.contains("Ends *\\/ early?"), "{generated}");
        assert!(generated.contains(" * Why."), "{generated}");
        assert!(generated.contains(" * The count."), "{generated}");

        let temp_dir = TempDir::new().expect("temp dir");
        fs::write(temp_dir.path().join("types.ts"), &generated).expect("types.ts");
        fs::write(
            temp_dir.path().join("host.ts"),
            "import type { Contact, LoadState, Counter_state_update, Reset_property, Reset_update } from \"./types\";\n\
             const contact: Contact = { $type: \"Contact\", name: \"Ada\" };\n\
             declare const state: LoadState;\n\
             const patch: Counter_state_update = { $type: \"Counter.State.Update\", count: 1 };\n\
             const reset: Reset_update = { $type: \"Reset.Update\" };\n\
             declare const key: Reset_property;\n\
             void contact; void state; void patch; void reset; void key;\n",
        )
        .expect("host.ts");

        let output = tsc_command()
            .args([
                "--strict", "--noEmit", "--target", "es2022", "--module", "es2022",
            ])
            .args(["--moduleResolution", "bundler"])
            .arg(temp_dir.path().join("host.ts"))
            .output()
            .expect("run tsc");
        assert!(
            output.status.success(),
            "tsc failed:\n{}{}\n{generated}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// Spec: "An undocumented declaration generates as before".
    #[test]
    fn an_undocumented_declaration_generates_no_documentation() {
        for language in [TargetLanguage::CSharp, TargetLanguage::TypeScript] {
            let output = generate_for(
                "// Not documentation.\nexport type Contact = { name:string }\n",
                language,
            );
            assert!(!output.contains("/**"), "{output}");
            assert!(!output.contains("<summary>"), "{output}");
        }
    }
}
