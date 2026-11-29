use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use fabric_rs_codegen::bootstrap_gen::{
    generate_native_bridge, generate_rust_bootstrap, relocate_runtime_loader,
};
use fabric_rs_codegen::build_sdk_index_from_jars;
use fabric_rs_codegen::mixin_gen::{generate_mixin_class, generate_mixin_trampolines};
use fabric_rs_codegen::subclass_gen::{generate_subclass_bytes, generate_subclass_trampolines};
use fabric_rs_core::index::SourceOrigin;
use fabric_rs_core::metadata::{
    EntrypointMeta, MixinMeta, MixinMethodKind, MixinMethodMeta, SubclassConstructorMeta,
    SubclassMeta, SubclassMethodMeta, SubclassSuperCallMeta,
};

#[test]
fn synthesized_classfiles_pass_jvm_bytecode_verifier() {
    let tmp = std::env::temp_dir().join("flr_v2_jvm_verify_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let clean_id = "test_verify";
    let loader_bytes = relocate_runtime_loader(clean_id, true).unwrap();
    let loader_path = tmp.join(format!("dev/fabricrs/mod_{clean_id}/FlrLoader.class"));
    fs::create_dir_all(loader_path.parent().unwrap()).unwrap();
    fs::write(&loader_path, &loader_bytes).unwrap();

    let bootstrap_bytes = generate_rust_bootstrap(
        "test_verify",
        "test_verify",
        clean_id,
        &[EntrypointMeta {
            entry_type: "main".to_string(),
            jni_symbol: "Java_dev_fabricrs_mod_1test_1verify_RustBootstrap_native_1main_1init"
                .to_string(),
            rust_fn: "native_main_init".to_string(),
        }],
        true,
        21,
    )
    .unwrap();
    let boot_path = tmp.join(format!("dev/fabricrs/mod_{clean_id}/RustBootstrap.class"));
    fs::write(&boot_path, &bootstrap_bytes).unwrap();

    let bridge_bytes = generate_native_bridge(clean_id, 21).unwrap();
    let bridge_path = tmp.join(format!("dev/fabricrs/mod_{clean_id}/NativeBridge.class"));
    fs::write(&bridge_path, &bridge_bytes).unwrap();

    let mixin_meta = MixinMeta {
        mixin_class: format!("dev.fabricrs.mod_{clean_id}.mixins.TestMixin"),
        target_class: "java/lang/String".to_string(),
        priority: 1000,
        side: "common".to_string(),
        remap: false,
        methods: vec![MixinMethodMeta {
            kind: MixinMethodKind::Inject,
            rust_fn_name: "on_len".to_string(),
            target_method: "length()I".to_string(),
            target_desc: "()I".to_string(),
            at: "HEAD".to_string(),
            at_value: None,
            cancellable: true,
            jni_symbol: "dummy".to_string(),
            field_name: None,
            arg_index: None,
            ordinal: None,
        }],
    };
    let tramp_bytes = generate_mixin_trampolines(clean_id, &[mixin_meta.clone()], 21)
        .unwrap()
        .unwrap();
    fs::write(
        tmp.join(format!("dev/fabricrs/mod_{clean_id}/MixinTrampolines.class")),
        &tramp_bytes,
    )
    .unwrap();

    let mut refmap = BTreeMap::new();
    let mixin_bytes = generate_mixin_class(clean_id, &mixin_meta, None, 21, &mut refmap).unwrap();
    let mx_path = tmp.join(format!("dev/fabricrs/mod_{clean_id}/mixins/TestMixin.class"));
    fs::create_dir_all(mx_path.parent().unwrap()).unwrap();
    fs::write(&mx_path, &mixin_bytes).unwrap();

    let sub_meta = SubclassMeta {
        java_class_name: format!("dev/fabricrs/mod_{clean_id}/sub/CustomObj"),
        super_class: "java/lang/Object".to_string(),
        interfaces: vec![],
        constructors: vec![SubclassConstructorMeta {
            descriptor: "()V".to_string(),
        }],
        methods: vec![
            SubclassMethodMeta {
                method_name: "toString".to_string(),
                descriptor: "()Ljava/lang/String;".to_string(),
                jni_symbol: "trampoline:custom_to_string".to_string(),
                is_static: false,
                pass_super_handle: true,
            },
            SubclassMethodMeta {
                method_name: "acceptLong".to_string(),
                descriptor: "(JD)V".to_string(),
                jni_symbol: "trampoline:accept_long".to_string(),
                is_static: false,
                pass_super_handle: false,
            },
        ],
        super_calls: vec![SubclassSuperCallMeta {
            bridge_name: "flrSuper_toString".to_string(),
            method_name: "toString".to_string(),
            descriptor: "()Ljava/lang/String;".to_string(),
        }],
        has_rust_handle: true,
    };
    let sub_tramp = generate_subclass_trampolines(clean_id, &[sub_meta.clone()], 21)
        .unwrap()
        .unwrap();
    fs::write(
        tmp.join(format!("dev/fabricrs/mod_{clean_id}/SubclassTrampolines.class")),
        &sub_tramp,
    )
    .unwrap();
    let sub_bytes = generate_subclass_bytes(clean_id, &sub_meta, None, 21).unwrap();
    let sub_path = tmp.join(format!("dev/fabricrs/mod_{clean_id}/sub/CustomObj.class"));
    fs::create_dir_all(sub_path.parent().unwrap()).unwrap();
    fs::write(&sub_path, &sub_bytes).unwrap();

    // Run `javap -v` on NativeBridge & CustomObj to prove JVM classfile structure is valid
    for p in [&loader_path, &boot_path, &bridge_path, &mx_path, &sub_path] {
        let out = Command::new("javap")
            .args(["-v", p.to_str().unwrap()])
            .output()
            .expect("javap must run");
        assert!(
            out.status.success(),
            "javap failed for {}: {}",
            p.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Run `java -Xverify:all` to verify StackMapTable & bytecode verification on NativeBridge!
    let verify_java = tmp.join("VerifyHarness.java");
    fs::write(
        &verify_java,
        format!(
            r#"public class VerifyHarness {{
    public static void main(String[] args) throws Exception {{
        Class.forName("dev.fabricrs.mod_{clean_id}.FlrLoader", false, VerifyHarness.class.getClassLoader());
        Class.forName("dev.fabricrs.mod_{clean_id}.NativeBridge", false, VerifyHarness.class.getClassLoader());
        Class.forName("dev.fabricrs.mod_{clean_id}.sub.CustomObj", false, VerifyHarness.class.getClassLoader());
        dev.fabricrs.mod_{clean_id}.NativeBridge nb = new dev.fabricrs.mod_{clean_id}.NativeBridge(0L);
        java.lang.reflect.Method hashMethod = Object.class.getMethod("hashCode");
        Object h = nb.invoke(nb, hashMethod, null);
        if (!(h instanceof Integer)) throw new AssertionError("hashCode failed");
        System.out.println("JVM_VERIFY_OK");
    }}
}}"#
        ),
    )
    .unwrap();

    let javac = Command::new("javac")
        .args(["-cp", tmp.to_str().unwrap(), verify_java.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        javac.status.success(),
        "javac failed: {}",
        String::from_utf8_lossy(&javac.stderr)
    );

    let java = Command::new("java")
        .args(["-Xverify:all", "-cp", tmp.to_str().unwrap(), "VerifyHarness"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&java.stdout);
    assert!(
        java.status.success() && stdout.contains("JVM_VERIFY_OK"),
        "java -Xverify:all failed:\nstdout: {stdout}\nstderr: {}",
        String::from_utf8_lossy(&java.stderr)
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn indexes_mc_26_3_jars_if_present() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let server_jar = manifest_dir.join("../../Test_server/versions/26.3/server-26.3.jar");
    let fapi_jar = manifest_dir.join("../../Test_server/mods/fabric-api-0.167.0+26.3.jar");
    if !server_jar.is_file() || !fapi_jar.is_file() {
        return;
    }

    let idx = build_sdk_index_from_jars(
        "26.3",
        "0.20.1",
        "0.167.0+26.3",
        &[
            (SourceOrigin::Minecraft, server_jar.as_path()),
            (SourceOrigin::FabricApi, fapi_jar.as_path()),
        ],
        None,
    )
    .unwrap();

    assert!(!idx.is_obfuscated);
    assert!(idx.find_class("net.minecraft.world.item.Item").is_some());
    assert!(idx.find_class("net.minecraft.resources.Identifier").is_some());
    assert!(idx
        .find_class("net.fabricmc.fabric.api.creativetab.v1.CreativeModeTabEvents")
        .is_some());
    assert!(idx.classes.len() > 3000);
}

#[test]
fn obfuscated_1_21_1_mappings_refmap_and_access_widener_work() {
    use fabric_rs_codegen::mixin_gen::{generate_mixins_json, generate_refmap_json};
    use fabric_rs_core::access_widener::AccessWidener;
    use fabric_rs_core::index::{ClassEntry, MethodEntry, SdkIndex};
    use fabric_rs_core::mojmap::{MappingMerger, Mojmap};
    use fabric_rs_core::tiny::TinyMappings;

    let moj_src = "\
net.minecraft.world.entity.LivingEntity -> btn:
    void jumpFromGround() -> fe
";
    let inter_src = "\
tiny\t2\t0\tofficial\tintermediary
c\tbtn\tnet/minecraft/class_1309
\tm\t()V\tfe\tmethod_6043
";
    let moj = Mojmap::parse(moj_src).unwrap();
    let inter = TinyMappings::parse(inter_src).unwrap();
    let merged = MappingMerger::merge(&moj, &inter).unwrap();

    let aw_named = AccessWidener::parse(
        "accessWidener\tv2\tnamed\nextendable\tclass\tnet/minecraft/world/entity/LivingEntity\naccessible\tmethod\tnet/minecraft/world/entity/LivingEntity\tjumpFromGround\t()V\n",
    )
    .unwrap();
    let aw_inter = aw_named.remap_to_intermediary(&merged);
    assert_eq!(aw_inter.namespace, "intermediary");
    let aw_text = aw_inter.serialize();
    assert!(aw_text.contains("net/minecraft/class_1309"));
    assert!(aw_text.contains("method_6043"));

    // Build obfuscated SdkIndex fixture and verify Mixin + Refmap synthesis
    let mut idx = SdkIndex::new("1.21.1", "0.16.9", "0.116.0", true, 65);
    idx.classes.insert(
        "net/minecraft/world/entity/LivingEntity".to_string(),
        ClassEntry {
            name: "net/minecraft/world/entity/LivingEntity".to_string(),
            runtime_name: "net/minecraft/class_1309".to_string(),
            super_name: Some("java/lang/Object".to_string()),
            interfaces: vec![],
            access_flags: 0x0401,
            methods: vec![MethodEntry {
                name: "jumpFromGround".to_string(),
                runtime_name: "method_6043".to_string(),
                descriptor: "()V".to_string(),
                runtime_descriptor: "()V".to_string(),
                access_flags: 0x0001,
                signature: None,
            }],
            fields: vec![],
            origin: SourceOrigin::Minecraft,
        },
    );

    let mixin_meta = MixinMeta {
        mixin_class: "dev.fabricrs.mod_legacy.mixins.MixinLiving".to_string(),
        target_class: "net/minecraft/world/entity/LivingEntity".to_string(),
        priority: 1000,
        side: "common".to_string(),
        remap: true,
        methods: vec![MixinMethodMeta {
            kind: MixinMethodKind::Inject,
            rust_fn_name: "on_jump".to_string(),
            target_method: "jumpFromGround()V".to_string(),
            target_desc: "()V".to_string(),
            at: "HEAD".to_string(),
            at_value: None,
            cancellable: true,
            jni_symbol: "dummy".to_string(),
            field_name: None,
            arg_index: None,
            ordinal: None,
        }],
    };
    let mut refmap = BTreeMap::new();
    let cls_bytes = generate_mixin_class("legacy", &mixin_meta, Some(&idx), 21, &mut refmap).unwrap();
    assert!(!cls_bytes.is_empty());
    let refmap_json = generate_refmap_json(&refmap);
    assert!(refmap_json.to_string().contains("Lnet/minecraft/class_1309;method_6043()V"));
    let cfg = generate_mixins_json("legacy", &[mixin_meta], 21, !refmap.is_empty());
    assert_eq!(cfg.refmap.as_deref(), Some("legacy.refmap.json"));
}

#[test]
fn obfuscated_at_target_accessor_and_interface_subclass_remap() {
    use fabric_rs_codegen::mixin_gen::generate_refmap_json;
    use fabric_rs_core::index::{ClassEntry, FieldEntry, MethodEntry, SdkIndex};

    let mut idx = SdkIndex::new("1.20.1", "0.20.1", "0.92.12", true, 61);
    idx.classes.insert(
        "net/minecraft/world/level/Level".to_string(),
        ClassEntry {
            name: "net/minecraft/world/level/Level".to_string(),
            runtime_name: "net/minecraft/class_1937".to_string(),
            super_name: Some("java/lang/Object".to_string()),
            interfaces: vec![],
            access_flags: 0x0421,
            methods: vec![],
            fields: vec![],
            origin: SourceOrigin::Minecraft,
        },
    );
    idx.classes.insert(
        "net/minecraft/world/entity/Entity".to_string(),
        ClassEntry {
            name: "net/minecraft/world/entity/Entity".to_string(),
            runtime_name: "net/minecraft/class_1297".to_string(),
            super_name: Some("java/lang/Object".to_string()),
            interfaces: vec![],
            access_flags: 0x0421,
            methods: vec![MethodEntry {
                name: "tick".to_string(),
                runtime_name: "method_5773".to_string(),
                descriptor: "()V".to_string(),
                runtime_descriptor: "()V".to_string(),
                access_flags: 0x0001,
                signature: None,
            }],
            fields: vec![FieldEntry {
                name: "level".to_string(),
                runtime_name: "field_6002".to_string(),
                descriptor: "Lnet/minecraft/world/level/Level;".to_string(),
                runtime_descriptor: "Lnet/minecraft/class_1937;".to_string(),
                access_flags: 0x0002,
            }],
            origin: SourceOrigin::Minecraft,
        },
    );
    idx.classes.insert(
        "net/minecraft/world/level/LevelAccessor".to_string(),
        ClassEntry {
            name: "net/minecraft/world/level/LevelAccessor".to_string(),
            runtime_name: "net/minecraft/class_1936".to_string(),
            super_name: None,
            interfaces: vec![],
            access_flags: 0x0601,
            methods: vec![MethodEntry {
                name: "getLevel".to_string(),
                runtime_name: "method_8400".to_string(),
                descriptor: "()Lnet/minecraft/world/level/Level;".to_string(),
                runtime_descriptor: "()Lnet/minecraft/class_1937;".to_string(),
                access_flags: 0x0401,
                signature: None,
            }],
            fields: vec![],
            origin: SourceOrigin::Minecraft,
        },
    );

    let mixin_meta = MixinMeta {
        mixin_class: "dev.fabricrs.mod_obf.mixins.EntityMixin".to_string(),
        target_class: "net/minecraft/world/entity/Entity".to_string(),
        priority: 1000,
        side: "common".to_string(),
        remap: true,
        methods: vec![
            MixinMethodMeta {
                kind: MixinMethodKind::Inject,
                rust_fn_name: "on_tick_invoke".to_string(),
                target_method: "tick()V".to_string(),
                target_desc: "()V".to_string(),
                at: "INVOKE".to_string(),
                at_value: Some("Lnet/minecraft/world/entity/Entity;tick()V".to_string()),
                cancellable: false,
                jni_symbol: "dummy".to_string(),
                field_name: None,
                arg_index: None,
                ordinal: None,
            },
            MixinMethodMeta {
                kind: MixinMethodKind::Accessor,
                rust_fn_name: "getLevel".to_string(),
                target_method: "getLevel".to_string(),
                target_desc: "()Lnet/minecraft/world/level/Level;".to_string(),
                at: "HEAD".to_string(),
                at_value: None,
                cancellable: false,
                jni_symbol: "dummy".to_string(),
                field_name: Some("level".to_string()),
                arg_index: None,
                ordinal: None,
            },
        ],
    };

    let mut refmap = BTreeMap::new();
    let mx_bytes = generate_mixin_class("obf", &mixin_meta, Some(&idx), 17, &mut refmap).unwrap();
    assert!(!mx_bytes.is_empty());
    let refmap_str = generate_refmap_json(&refmap).to_string();
    assert!(refmap_str.contains("Lnet/minecraft/class_1297;method_5773()V"));
    assert!(refmap_str.contains("field_6002"));

    // Verify Accessor descriptor inside bytecode was remapped from named Level -> class_1937
    assert!(
        mx_bytes
            .windows(b"()Lnet/minecraft/class_1937;".len())
            .any(|w| w == b"()Lnet/minecraft/class_1937;"),
        "Accessor descriptor must be remapped to intermediary class"
    );

    // Verify Subclass implementing interface resolves obfuscated method from sub.interfaces
    let sub_meta = SubclassMeta {
        java_class_name: "dev/fabricrs/mod_obf/sub/CustomAccessor".to_string(),
        super_class: "java/lang/Object".to_string(),
        interfaces: vec!["net/minecraft/world/level/LevelAccessor".to_string()],
        constructors: vec![],
        methods: vec![SubclassMethodMeta {
            method_name: "getLevel".to_string(),
            descriptor: "()Lnet/minecraft/world/level/Level;".to_string(),
            jni_symbol: "trampoline:custom_get_level".to_string(),
            is_static: false,
            pass_super_handle: false,
        }],
        super_calls: vec![],
        has_rust_handle: false,
    };
    let sub_bytes = generate_subclass_bytes("obf", &sub_meta, Some(&idx), 17).unwrap();
    assert!(
        sub_bytes.windows(b"method_8400".len()).any(|w| w == b"method_8400"),
        "Interface-implemented method name must be remapped"
    );
}
