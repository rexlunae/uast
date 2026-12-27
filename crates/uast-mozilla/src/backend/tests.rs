use super::{
    Backend, export_path, is_unified, label, name, object_name, origin, parse, source_dir,
    source_dir_in, tree_path,
};

const FRAGMENT: &str = r##"# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0.

srcdir = /home/me/firefox/xpcom/components
include $(DEPTH)/config/autoconf.mk

DEFINES += -DMOZ_XPCOM=1 -DMOZ_BUILD
CXXFLAGS += -fno-rtti -fno-exceptions
CXX = clang++
LOCAL_INCLUDES += -I$(DEPTH)/dist/include -I/home/me/firefox/xpcom/components

CPPSRCS = \
	nsComponentManager.cpp \
	nsCategoryManager.cpp

SOURCES = \
	nsCategory.cpp

OBJS = nsComponentManager.o nsCategoryManager.o nsCategory.o \
	$(DEPTH)/obj-xpcom_base/base/nsBase.o

LIBRARY_NAME = xpcomcomponents_s
"##;

#[test]
fn a_fragment_gives_sources_flags_and_objects() {
    let parsed = parse(FRAGMENT);
    assert_eq!(
        parsed.sources,
        [
            "nsComponentManager.cpp",
            "nsCategoryManager.cpp",
            "nsCategory.cpp"
        ]
    );
    assert_eq!(
        parsed.objects,
        ["nsComponentManager", "nsCategoryManager", "nsCategory"]
    );
    assert_eq!(
        parsed.links,
        [
            "nsComponentManager.o",
            "nsCategoryManager.o",
            "nsCategory.o",
            "$(DEPTH)/obj-xpcom_base/base/nsBase.o"
        ]
    );
    assert_eq!(parsed.defines, ["-DMOZ_XPCOM=1", "-DMOZ_BUILD"]);
    assert_eq!(parsed.flags, ["-fno-rtti", "-fno-exceptions"]);
    assert_eq!(
        parsed.include_dirs,
        ["$(DEPTH)/dist/include", "/home/me/firefox/xpcom/components"]
    );
    assert_eq!(parsed.compiler.as_deref(), Some("clang++"));
    assert_eq!(
        parsed.directory.as_deref(),
        Some("/home/me/firefox/xpcom/components")
    );
    assert!(!parsed.shared);
    assert_eq!(parsed.library.as_deref(), Some("xpcomcomponents_s"));
}

#[test]
fn the_effective_flags_are_read_for_each_language() {
    let parsed = parse("COMPUTED_CXXFLAGS += -DUSE_CPP_IMPL -fno-exceptions\n");
    assert_eq!(parsed.flags_cpp, ["-DUSE_CPP_IMPL", "-fno-exceptions"]);
    assert!(parsed.cpp_flags_written);
    assert!(parsed.flags_c.is_empty());
    assert!(!parsed.c_flags_written);
    assert!(parsed.flags.is_empty());
}

#[test]
fn the_ordinary_flags_accumulate_until_computed_ones_replace_them() {
    let parsed = parse("CXXFLAGS += -fno-rtti\nCXXFLAGS += -DENABLE_FEATURE\n");
    assert_eq!(parsed.flags, ["-fno-rtti", "-DENABLE_FEATURE"]);
    let parsed = parse("CXXFLAGS += -fno-rtti\nCOMPUTED_CXXFLAGS += -DCPP_ONLY\n");
    assert_eq!(parsed.flags, ["-fno-rtti"]);
    assert_eq!(parsed.flags_cpp, ["-DCPP_ONLY"]);
}

#[test]
fn compiler_arguments_keep_their_order_and_their_pairs() {
    let parsed = parse(
        "COMPUTED_CXXFLAGS += -include config.h -include features.h\n\
         LOCAL_INCLUDES += -I$(srcdir)/headers -I/obj/dist/include\n",
    );
    assert_eq!(
        parsed.flags_cpp,
        ["-include", "config.h", "-include", "features.h"]
    );
    assert_eq!(
        parsed.include_dirs,
        ["$(srcdir)/headers", "/obj/dist/include"]
    );
}

#[test]
fn a_link_names_the_libraries_it_is_linked_with() {
    let parsed = parse(
        "REAL_LIBRARY := foo\n\
         LIBRARY := $(REAL_LIBRARY)\n\
         STATIC_LIBS += $(DEPTH)/real/foo.a\n\
         SHARED_LIBS += $(DEPTH)/dist/bin/qux.so\n",
    );
    assert_eq!(parsed.library.as_deref(), Some("foo"));
    assert_eq!(parsed.static_libs, ["$(DEPTH)/real/foo.a"]);
    assert_eq!(parsed.shared_libs, ["$(DEPTH)/dist/bin/qux.so"]);
}

#[test]
fn an_object_directory_names_the_source_directory_it_stands_for() {
    assert_eq!(
        source_dir("out/uast-to-rust/xpcom/base"),
        "uast-to-rust/xpcom/base"
    );
    assert_eq!(
        source_dir_in("out/uast-to-rust/xpcom/base", Some("out/uast-to-rust")),
        "xpcom/base"
    );
    assert_eq!(
        source_dir_in("out/uast-to-rust", Some("out/uast-to-rust")),
        ""
    );
    assert_eq!(source_dir("obj-firefox/xpcom/base"), "xpcom/base");
    assert_eq!(source_dir("obj-firefox"), "");
}

#[test]
fn a_directory_has_a_label_and_a_name() {
    assert_eq!(label("xpcom/components"), "//xpcom/components:components");
    assert_eq!(name("js/src/jit"), "jit");
    assert_eq!(name("3rd/party"), "party");
    assert_eq!(name("3rd party"), "_3rd_party");
    assert_eq!(name(""), "root");
}

#[test]
fn a_shared_library_is_told_from_a_static_one() {
    assert!(!parse("SHARED_LIBRARY_LIBS = a.so\n").shared);
    assert!(parse("LIBRARY_NAME = xul\nSHARED_LIBRARY = xul.so\n").shared);
}

#[test]
fn a_source_is_located_in_its_directory() {
    let at = |path: &str| tree_path("xpcom/components", path);
    assert_eq!(
        at("$(srcdir)/./nsComponentManager.cpp").as_deref(),
        Some("xpcom/components/nsComponentManager.cpp")
    );
    assert_eq!(
        at("$(topsrcdir)/widget/nsWidget.cpp").as_deref(),
        Some("widget/nsWidget.cpp")
    );
    assert_eq!(
        at("$(DEPTH)/obj-xpcom_components/x.o").as_deref(),
        Some("obj-xpcom_components/x.o")
    );
    assert_eq!(
        at("/home/me/firefox/xpcom/components/nsX.cpp").as_deref(),
        Some("home/me/firefox/xpcom/components/nsX.cpp")
    );
    assert_eq!(tree_path("", "nsX.cpp").as_deref(), Some("nsX.cpp"));
    assert_eq!(at("$(LIBRARY_NAME).o"), None);
    assert_eq!(at("foo/$(BAR)/x.cpp"), None);
    assert_eq!(at("$(srcdir)/../x.cpp").as_deref(), Some("xpcom/x.cpp"));
    assert_eq!(
        at("nsCategory.cpp").as_deref(),
        Some("xpcom/components/nsCategory.cpp")
    );
    assert_eq!(
        at("../outside/x.cpp").as_deref(),
        Some("xpcom/outside/x.cpp")
    );
    assert_eq!(tree_path("", "../outside/x.cpp"), None);
}

#[test]
fn a_fragments_own_variables_are_resolved() {
    let parsed = parse(
        "UNIFIED_CPPSRCS := Unified_cpp_xpcom_base0.cpp\n\
         CPPSRCS += $(UNIFIED_CPPSRCS) $(srcdir)/nsCycleCollector.cpp\n",
    );
    assert_eq!(parsed.unified, ["Unified_cpp_xpcom_base0.cpp"]);
    assert_eq!(parsed.sources, ["$(srcdir)/nsCycleCollector.cpp"]);
    let parsed = parse(
        "nsBase.o: $(topsrcdir)/xpcom/base/nsBase.cpp\n\
         nsBase.o: nsBase.h\n",
    );
    assert_eq!(parsed, Backend::default());
}

#[test]
fn the_directory_holding_mozinfo_is_the_one_searched() {
    assert_eq!(origin("out/build/mozinfo.json"), "out/build");
    assert_eq!(
        origin("out/uast-to-rust/build/mozinfo.json"),
        "out/uast-to-rust/build"
    );
}

#[test]
fn unified_units_objects_and_exports_are_recognized() {
    assert!(is_unified("Unified_cpp_xpcom_base0.cpp"));
    assert!(!is_unified("nsBase.cpp"));
    assert_eq!(object_name("xpcom/base/nsBase.cpp"), "nsBase");
    assert_eq!(
        export_path("xpcom/components", "./mozilla/Foo.h").as_deref(),
        Some("xpcom/components/mozilla/Foo.h")
    );
}
