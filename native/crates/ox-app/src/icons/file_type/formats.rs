// SPDX-License-Identifier: AGPL-3.0-only
//! The formats of text, source code, scripts, web pages and settings files,
//! and the pictures of each (owner, 2026-12-22).

use super::{Designs, Icon};

/// The format named on a plain text file's page. Markup and logs have a
/// colour and symbol of their own, as in a list of small icons, which carry
/// no name, a `README.md` would otherwise look like any note (owner,
/// 2026-12-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum PlainFormat {
    /// Text known only by its content type, such as `README`: the page of
    /// `.txt` without a name.
    Other,
    /// Plain text.
    Txt,
    /// Markdown.
    Md,
    /// `reStructuredText`.
    Rst,
    /// Log files.
    Log,
}

impl PlainFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [PlainFormat; 5] = [
        PlainFormat::Other,
        PlainFormat::Txt,
        PlainFormat::Md,
        PlainFormat::Rst,
        PlainFormat::Log,
    ];

    /// The format's pictures.
    pub(super) const fn designs(self) -> Designs {
        match self {
            PlainFormat::Other => Designs::unnamed([
                Icon::TypeTextColor20,
                Icon::TypeTextColor32,
                Icon::TypeTextColor48,
            ]),
            PlainFormat::Txt => Designs::labelled(
                [
                    Icon::TypeTextColor20,
                    Icon::TypeTextColor32,
                    Icon::TypeTextColor48,
                ],
                Icon::TypeTextTxtColor32,
                Icon::TypeTextTxtColor48,
            ),
            PlainFormat::Md => Designs::labelled(
                [
                    Icon::TypeTextMarkupColor20,
                    Icon::TypeTextMarkupColor32,
                    Icon::TypeTextMarkupColor48,
                ],
                Icon::TypeTextMarkupMdColor32,
                Icon::TypeTextMarkupMdColor48,
            ),
            PlainFormat::Rst => Designs::labelled(
                [
                    Icon::TypeTextMarkupColor20,
                    Icon::TypeTextMarkupColor32,
                    Icon::TypeTextMarkupColor48,
                ],
                Icon::TypeTextMarkupRstColor32,
                Icon::TypeTextMarkupRstColor48,
            ),
            PlainFormat::Log => Designs::labelled(
                [
                    Icon::TypeTextLogColor20,
                    Icon::TypeTextLogColor32,
                    Icon::TypeTextLogColor48,
                ],
                Icon::TypeTextLogLogColor32,
                Icon::TypeTextLogLogColor48,
            ),
        }
    }
}

/// The format named on a page of source code, a style sheet or structured
/// text. Each language has the colour its community uses, never its logo,
/// and a symbol for its kind: `</>` for languages, braces and an indented
/// list for data, a paint bucket for style sheets, a cylinder for queries
/// (owner, 2026-12-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CodeFormat {
    /// Source code of any other language, and the code picture Settings >
    /// File icons offers.
    Other,
    /// JSON.
    Json,
    /// YAML.
    Yaml,
    /// TOML.
    Toml,
    /// XML.
    Xml,
    /// SQL queries.
    Sql,
    /// CSS.
    Css,
    /// Sass in its SCSS syntax.
    Scss,
    /// Sass in its indented syntax.
    Sass,
    /// Less.
    Less,
    /// JavaScript.
    Js,
    /// JavaScript with JSX.
    Jsx,
    /// TypeScript.
    Ts,
    /// TypeScript with JSX.
    Tsx,
    /// PHP.
    Php,
    /// Python.
    Py,
    /// Rust.
    Rs,
    /// C.
    C,
    /// C and C++ headers (`.h`).
    H,
    /// C++.
    Cpp,
    /// C++ headers (`.hpp`).
    Hpp,
    /// C#.
    Cs,
    /// Go.
    Go,
    /// Java.
    Java,
    /// Kotlin.
    Kt,
    /// Swift.
    Swift,
    /// Ruby.
    Rb,
    /// Lua.
    Lua,
    /// Vue components.
    Vue,
}

impl CodeFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [CodeFormat; 29] = [
        CodeFormat::Other,
        CodeFormat::Json,
        CodeFormat::Yaml,
        CodeFormat::Toml,
        CodeFormat::Xml,
        CodeFormat::Sql,
        CodeFormat::Css,
        CodeFormat::Scss,
        CodeFormat::Sass,
        CodeFormat::Less,
        CodeFormat::Js,
        CodeFormat::Jsx,
        CodeFormat::Ts,
        CodeFormat::Tsx,
        CodeFormat::Php,
        CodeFormat::Py,
        CodeFormat::Rs,
        CodeFormat::C,
        CodeFormat::H,
        CodeFormat::Cpp,
        CodeFormat::Hpp,
        CodeFormat::Cs,
        CodeFormat::Go,
        CodeFormat::Java,
        CodeFormat::Kt,
        CodeFormat::Swift,
        CodeFormat::Rb,
        CodeFormat::Lua,
        CodeFormat::Vue,
    ];

    /// The format's pictures.
    #[expect(clippy::too_many_lines, reason = "one arm per format")]
    pub(super) const fn designs(self) -> Designs {
        match self {
            CodeFormat::Other => Designs::unnamed([
                Icon::TypeCodeColor20,
                Icon::TypeCodeColor32,
                Icon::TypeCodeColor48,
            ]),
            CodeFormat::Json => Designs::labelled(
                [
                    Icon::TypeCodeJsonColor20,
                    Icon::TypeCodeJsonColor32,
                    Icon::TypeCodeJsonColor48,
                ],
                Icon::TypeCodeJsonJsonColor32,
                Icon::TypeCodeJsonJsonColor48,
            ),
            CodeFormat::Yaml => Designs::labelled(
                [
                    Icon::TypeCodeYamlColor20,
                    Icon::TypeCodeYamlColor32,
                    Icon::TypeCodeYamlColor48,
                ],
                Icon::TypeCodeYamlYamlColor32,
                Icon::TypeCodeYamlYamlColor48,
            ),
            CodeFormat::Toml => Designs::labelled(
                [
                    Icon::TypeCodeTomlColor20,
                    Icon::TypeCodeTomlColor32,
                    Icon::TypeCodeTomlColor48,
                ],
                Icon::TypeCodeTomlTomlColor32,
                Icon::TypeCodeTomlTomlColor48,
            ),
            CodeFormat::Xml => Designs::labelled(
                [
                    Icon::TypeCodeXmlColor20,
                    Icon::TypeCodeXmlColor32,
                    Icon::TypeCodeXmlColor48,
                ],
                Icon::TypeCodeXmlXmlColor32,
                Icon::TypeCodeXmlXmlColor48,
            ),
            CodeFormat::Sql => Designs::labelled(
                [
                    Icon::TypeCodeSqlColor20,
                    Icon::TypeCodeSqlColor32,
                    Icon::TypeCodeSqlColor48,
                ],
                Icon::TypeCodeSqlSqlColor32,
                Icon::TypeCodeSqlSqlColor48,
            ),
            CodeFormat::Css => Designs::labelled(
                [
                    Icon::TypeCodeCssColor20,
                    Icon::TypeCodeCssColor32,
                    Icon::TypeCodeCssColor48,
                ],
                Icon::TypeCodeCssCssColor32,
                Icon::TypeCodeCssCssColor48,
            ),
            CodeFormat::Scss => Designs::labelled(
                [
                    Icon::TypeCodeSassColor20,
                    Icon::TypeCodeSassColor32,
                    Icon::TypeCodeSassColor48,
                ],
                Icon::TypeCodeSassScssColor32,
                Icon::TypeCodeSassScssColor48,
            ),
            CodeFormat::Sass => Designs::labelled(
                [
                    Icon::TypeCodeSassColor20,
                    Icon::TypeCodeSassColor32,
                    Icon::TypeCodeSassColor48,
                ],
                Icon::TypeCodeSassSassColor32,
                Icon::TypeCodeSassSassColor48,
            ),
            CodeFormat::Less => Designs::labelled(
                [
                    Icon::TypeCodeLessColor20,
                    Icon::TypeCodeLessColor32,
                    Icon::TypeCodeLessColor48,
                ],
                Icon::TypeCodeLessLessColor32,
                Icon::TypeCodeLessLessColor48,
            ),
            CodeFormat::Js => Designs::labelled(
                [
                    Icon::TypeCodeJsColor20,
                    Icon::TypeCodeJsColor32,
                    Icon::TypeCodeJsColor48,
                ],
                Icon::TypeCodeJsJsColor32,
                Icon::TypeCodeJsJsColor48,
            ),
            CodeFormat::Jsx => Designs::labelled(
                [
                    Icon::TypeCodeJsColor20,
                    Icon::TypeCodeJsColor32,
                    Icon::TypeCodeJsColor48,
                ],
                Icon::TypeCodeJsJsxColor32,
                Icon::TypeCodeJsJsxColor48,
            ),
            CodeFormat::Ts => Designs::labelled(
                [
                    Icon::TypeCodeTsColor20,
                    Icon::TypeCodeTsColor32,
                    Icon::TypeCodeTsColor48,
                ],
                Icon::TypeCodeTsTsColor32,
                Icon::TypeCodeTsTsColor48,
            ),
            CodeFormat::Tsx => Designs::labelled(
                [
                    Icon::TypeCodeTsColor20,
                    Icon::TypeCodeTsColor32,
                    Icon::TypeCodeTsColor48,
                ],
                Icon::TypeCodeTsTsxColor32,
                Icon::TypeCodeTsTsxColor48,
            ),
            CodeFormat::Php => Designs::labelled(
                [
                    Icon::TypeCodePhpColor20,
                    Icon::TypeCodePhpColor32,
                    Icon::TypeCodePhpColor48,
                ],
                Icon::TypeCodePhpPhpColor32,
                Icon::TypeCodePhpPhpColor48,
            ),
            CodeFormat::Py => Designs::labelled(
                [
                    Icon::TypeCodePyColor20,
                    Icon::TypeCodePyColor32,
                    Icon::TypeCodePyColor48,
                ],
                Icon::TypeCodePyPyColor32,
                Icon::TypeCodePyPyColor48,
            ),
            CodeFormat::Rs => Designs::labelled(
                [
                    Icon::TypeCodeRsColor20,
                    Icon::TypeCodeRsColor32,
                    Icon::TypeCodeRsColor48,
                ],
                Icon::TypeCodeRsRsColor32,
                Icon::TypeCodeRsRsColor48,
            ),
            CodeFormat::C => Designs::labelled(
                [
                    Icon::TypeCodeCColor20,
                    Icon::TypeCodeCColor32,
                    Icon::TypeCodeCColor48,
                ],
                Icon::TypeCodeCCColor32,
                Icon::TypeCodeCCColor48,
            ),
            CodeFormat::H => Designs::labelled(
                [
                    Icon::TypeCodeCColor20,
                    Icon::TypeCodeCColor32,
                    Icon::TypeCodeCColor48,
                ],
                Icon::TypeCodeCHColor32,
                Icon::TypeCodeCHColor48,
            ),
            CodeFormat::Cpp => Designs::labelled(
                [
                    Icon::TypeCodeCppColor20,
                    Icon::TypeCodeCppColor32,
                    Icon::TypeCodeCppColor48,
                ],
                Icon::TypeCodeCppCppColor32,
                Icon::TypeCodeCppCppColor48,
            ),
            CodeFormat::Hpp => Designs::labelled(
                [
                    Icon::TypeCodeCppColor20,
                    Icon::TypeCodeCppColor32,
                    Icon::TypeCodeCppColor48,
                ],
                Icon::TypeCodeCppHppColor32,
                Icon::TypeCodeCppHppColor48,
            ),
            CodeFormat::Cs => Designs::labelled(
                [
                    Icon::TypeCodeCsColor20,
                    Icon::TypeCodeCsColor32,
                    Icon::TypeCodeCsColor48,
                ],
                Icon::TypeCodeCsCsharpColor32,
                Icon::TypeCodeCsCsharpColor48,
            ),
            CodeFormat::Go => Designs::labelled(
                [
                    Icon::TypeCodeGoColor20,
                    Icon::TypeCodeGoColor32,
                    Icon::TypeCodeGoColor48,
                ],
                Icon::TypeCodeGoGoColor32,
                Icon::TypeCodeGoGoColor48,
            ),
            CodeFormat::Java => Designs::labelled(
                [
                    Icon::TypeCodeJavaColor20,
                    Icon::TypeCodeJavaColor32,
                    Icon::TypeCodeJavaColor48,
                ],
                Icon::TypeCodeJavaJavaColor32,
                Icon::TypeCodeJavaJavaColor48,
            ),
            CodeFormat::Kt => Designs::labelled(
                [
                    Icon::TypeCodeKtColor20,
                    Icon::TypeCodeKtColor32,
                    Icon::TypeCodeKtColor48,
                ],
                Icon::TypeCodeKtKtColor32,
                Icon::TypeCodeKtKtColor48,
            ),
            CodeFormat::Swift => Designs::labelled(
                [
                    Icon::TypeCodeSwiftColor20,
                    Icon::TypeCodeSwiftColor32,
                    Icon::TypeCodeSwiftColor48,
                ],
                Icon::TypeCodeSwiftSwiftColor32,
                Icon::TypeCodeSwiftSwiftColor48,
            ),
            CodeFormat::Rb => Designs::labelled(
                [
                    Icon::TypeCodeRbColor20,
                    Icon::TypeCodeRbColor32,
                    Icon::TypeCodeRbColor48,
                ],
                Icon::TypeCodeRbRbColor32,
                Icon::TypeCodeRbRbColor48,
            ),
            CodeFormat::Lua => Designs::labelled(
                [
                    Icon::TypeCodeLuaColor20,
                    Icon::TypeCodeLuaColor32,
                    Icon::TypeCodeLuaColor48,
                ],
                Icon::TypeCodeLuaLuaColor32,
                Icon::TypeCodeLuaLuaColor48,
            ),
            CodeFormat::Vue => Designs::labelled(
                [
                    Icon::TypeCodeVueColor20,
                    Icon::TypeCodeVueColor32,
                    Icon::TypeCodeVueColor48,
                ],
                Icon::TypeCodeVueVueColor32,
                Icon::TypeCodeVueVueColor48,
            ),
        }
    }
}

/// The format named on a script's page. All share the console window, on
/// slate but for `PowerShell`'s blue (owner, 2026-12-22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ScriptFormat {
    /// A script known only by its content type, and the script picture
    /// Settings > File icons offers.
    Other,
    /// Shell scripts.
    Sh,
    /// Bash scripts.
    Bash,
    /// Z shell scripts.
    Zsh,
    /// fish scripts.
    Fish,
    /// Batch files.
    Bat,
    /// Windows command scripts.
    Cmd,
    /// `VBScript`.
    Vbs,
    /// `PowerShell` scripts.
    Ps1,
}

impl ScriptFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [ScriptFormat; 9] = [
        ScriptFormat::Other,
        ScriptFormat::Sh,
        ScriptFormat::Bash,
        ScriptFormat::Zsh,
        ScriptFormat::Fish,
        ScriptFormat::Bat,
        ScriptFormat::Cmd,
        ScriptFormat::Vbs,
        ScriptFormat::Ps1,
    ];

    /// The format's pictures.
    pub(super) const fn designs(self) -> Designs {
        match self {
            ScriptFormat::Other => Designs::unnamed([
                Icon::TypeScriptColor20,
                Icon::TypeScriptColor32,
                Icon::TypeScriptColor48,
            ]),
            ScriptFormat::Sh => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptShColor32,
                Icon::TypeScriptShColor48,
            ),
            ScriptFormat::Bash => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptBashColor32,
                Icon::TypeScriptBashColor48,
            ),
            ScriptFormat::Zsh => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptZshColor32,
                Icon::TypeScriptZshColor48,
            ),
            ScriptFormat::Fish => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptFishColor32,
                Icon::TypeScriptFishColor48,
            ),
            ScriptFormat::Bat => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptBatColor32,
                Icon::TypeScriptBatColor48,
            ),
            ScriptFormat::Cmd => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptCmdColor32,
                Icon::TypeScriptCmdColor48,
            ),
            ScriptFormat::Vbs => Designs::labelled(
                [
                    Icon::TypeScriptColor20,
                    Icon::TypeScriptColor32,
                    Icon::TypeScriptColor48,
                ],
                Icon::TypeScriptVbsColor32,
                Icon::TypeScriptVbsColor48,
            ),
            ScriptFormat::Ps1 => Designs::labelled(
                [
                    Icon::TypeScriptPs1Color20,
                    Icon::TypeScriptPs1Color32,
                    Icon::TypeScriptPs1Color48,
                ],
                Icon::TypeScriptPs1Ps1Color32,
                Icon::TypeScriptPs1Ps1Color48,
            ),
        }
    }
}

/// The format named on a web page's page. All share the globe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum WebFormat {
    /// Web archives (`.mht`) and `.webloc` shortcuts, and the web picture
    /// Settings > File icons offers.
    Other,
    /// Web pages.
    Html,
    /// Internet shortcuts.
    Url,
}

impl WebFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [WebFormat; 3] = [WebFormat::Other, WebFormat::Html, WebFormat::Url];

    /// The format's pictures.
    pub(super) const fn designs(self) -> Designs {
        match self {
            WebFormat::Other => {
                Designs::unnamed([Icon::TypeWebColor20, Icon::TypeWebColor32, Icon::TypeWebColor48])
            }
            WebFormat::Html => Designs::labelled(
                [Icon::TypeWebColor20, Icon::TypeWebColor32, Icon::TypeWebColor48],
                Icon::TypeWebHtmlColor32,
                Icon::TypeWebHtmlColor48,
            ),
            WebFormat::Url => Designs::labelled(
                [Icon::TypeWebColor20, Icon::TypeWebColor32, Icon::TypeWebColor48],
                Icon::TypeWebUrlColor32,
                Icon::TypeWebUrlColor48,
            ),
        }
    }
}

/// The format named on a settings or system file's page. All share the
/// gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ConfigFormat {
    /// Other settings and system files (`.properties`, `.config`, `.drv`,
    /// `.ocx`), and the picture Settings > File icons offers.
    Other,
    /// INI files.
    Ini,
    /// `.cfg` settings files.
    Cfg,
    /// `.conf` settings files.
    Conf,
    /// Registry files.
    Reg,
    /// Setup information files.
    Inf,
    /// Windows libraries.
    Dll,
    /// Linux libraries.
    So,
    /// Windows system files.
    Sys,
}

impl ConfigFormat {
    /// Every format, for the tests.
    #[cfg(test)]
    pub(crate) const ALL: [ConfigFormat; 9] = [
        ConfigFormat::Other,
        ConfigFormat::Ini,
        ConfigFormat::Cfg,
        ConfigFormat::Conf,
        ConfigFormat::Reg,
        ConfigFormat::Inf,
        ConfigFormat::Dll,
        ConfigFormat::So,
        ConfigFormat::Sys,
    ];

    /// The format's pictures.
    pub(super) const fn designs(self) -> Designs {
        match self {
            ConfigFormat::Other => Designs::unnamed([
                Icon::TypeConfigColor20,
                Icon::TypeConfigColor32,
                Icon::TypeConfigColor48,
            ]),
            ConfigFormat::Ini => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigIniColor32,
                Icon::TypeConfigIniColor48,
            ),
            ConfigFormat::Cfg => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigCfgColor32,
                Icon::TypeConfigCfgColor48,
            ),
            ConfigFormat::Conf => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigConfColor32,
                Icon::TypeConfigConfColor48,
            ),
            ConfigFormat::Reg => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigRegColor32,
                Icon::TypeConfigRegColor48,
            ),
            ConfigFormat::Inf => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigInfColor32,
                Icon::TypeConfigInfColor48,
            ),
            ConfigFormat::Dll => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigDllColor32,
                Icon::TypeConfigDllColor48,
            ),
            ConfigFormat::So => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigSoColor32,
                Icon::TypeConfigSoColor48,
            ),
            ConfigFormat::Sys => Designs::labelled(
                [
                    Icon::TypeConfigColor20,
                    Icon::TypeConfigColor32,
                    Icon::TypeConfigColor48,
                ],
                Icon::TypeConfigSysColor32,
                Icon::TypeConfigSysColor48,
            ),
        }
    }
}
