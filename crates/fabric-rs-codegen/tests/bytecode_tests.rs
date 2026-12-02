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
    let tramp_bytes = generate_mixin_trampolines(clean_id, std::slice::from_ref(&mixin_meta), 21)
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
                signature: None,
            },
            SubclassMethodMeta {
                method_name: "acceptLong".to_string(),
                descriptor: "(JD)V".to_string(),
                jni_symbol: "trampoline:accept_long".to_string(),
                is_static: false,
                pass_super_handle: false,
                signature: None,
            },
        ],
        super_calls: vec![SubclassSuperCallMeta {
            bridge_name: "flrSuper_toString".to_string(),
            method_name: "toString".to_string(),
            descriptor: "()Ljava/lang/String;".to_string(),
        }],
        has_rust_handle: true,
        signature: None,
    };
    let sub_tramp = generate_subclass_trampolines(clean_id, std::slice::from_ref(&sub_meta), 21)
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
            signature: None,
        }],
        super_calls: vec![],
        has_rust_handle: false,
        signature: None,
    };
    let sub_bytes = generate_subclass_bytes("obf", &sub_meta, Some(&idx), 17).unwrap();
    assert!(
        sub_bytes.windows(b"method_8400".len()).any(|w| w == b"method_8400"),
        "Interface-implemented method name must be remapped"
    );
}

#[test]
fn cfg_stack_map_invokedynamic_signature_and_nestmates_pass_jvm_verifier() {
    use fabric_rs_codegen::jvm_writer::access_flags::*;
    use fabric_rs_codegen::jvm_writer::opcodes::*;
    use fabric_rs_codegen::jvm_writer::{
        ClassWriter, CodeWriter, ExceptionHandler, FieldWriter, InnerClassEntry, MethodHandleKind,
        MethodWriter,
    };

    let tmp = std::env::temp_dir().join("flr_v2_advanced_jvm_verify_test");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    // 1. CFG auto StackMapTable + INVOKEDYNAMIC + long/double constants + switch + try/catch
    let cfg_cls = "dev/fabricrs/test/CfgAndIndy";
    let mut cw = ClassWriter::new(cfg_cls, "java/lang/Object", ACC_PUBLIC | ACC_SUPER, 21);

    // private static String greet(String name) -> "hi:" + name
    let sb_init = cw.cp.add_methodref("java/lang/StringBuilder", "<init>", "()V");
    let sb_append = cw.cp.add_methodref(
        "java/lang/StringBuilder",
        "append",
        "(Ljava/lang/String;)Ljava/lang/StringBuilder;",
    );
    let sb_tostr = cw
        .cp
        .add_methodref("java/lang/StringBuilder", "toString", "()Ljava/lang/String;");
    let hi_str = cw.cp.add_string("hi:");
    let mut greet_code = CodeWriter::with_auto_frames();
    greet_code.emit_u8(NEW);
    greet_code.emit_u16(cw.cp.add_class("java/lang/StringBuilder"));
    greet_code.emit_u8(DUP);
    greet_code.emit_u8(INVOKESPECIAL);
    greet_code.emit_u16(sb_init);
    greet_code.emit_ldc(hi_str);
    greet_code.emit_u8(INVOKEVIRTUAL);
    greet_code.emit_u16(sb_append);
    greet_code.emit_aload(0);
    greet_code.emit_u8(INVOKEVIRTUAL);
    greet_code.emit_u16(sb_append);
    greet_code.emit_u8(INVOKEVIRTUAL);
    greet_code.emit_u16(sb_tostr);
    greet_code.emit_u8(ARETURN);
    cw.add_method(MethodWriter {
        access_flags: ACC_PRIVATE | ACC_STATIC,
        name: "greet".to_string(),
        descriptor: "(Ljava/lang/String;)Ljava/lang/String;".to_string(),
        code: Some(greet_code),
        annotations: Vec::new(),
    });

    // public static int branchLoopAndSwitch(int n, long base):
    // loops 0..n adding 1 to acc (wide long local) then switches on (n % 2) with tableswitch & try-catch
    let mut m1 = CodeWriter::with_auto_frames();
    let loop_hdr = m1.new_label();
    let loop_exit = m1.new_label();
    let try_start = m1.new_label();
    let try_end = m1.new_label();
    let catch_lbl = m1.new_label();
    let sw_case0 = m1.new_label();
    let sw_case1 = m1.new_label();
    let sw_def = m1.new_label();

    // slot 0: int n, slot 1-2: long base, slot 3: int i, slot 4-5: long acc
    m1.emit_u8(ICONST_0);
    m1.emit_u8(ISTORE_3);
    let long_seven = cw.cp.add_long(7);
    m1.emit_u8(LDC2_W);
    m1.emit_u16(long_seven);
    m1.emit_u8(LSTORE);
    m1.emit_u8(4);

    m1.bind_label(loop_hdr);
    m1.emit_u8(ILOAD_3);
    m1.emit_u8(ILOAD_0);
    m1.emit_jump(IF_ICMPGE, loop_exit);
    m1.emit_u8(LLOAD);
    m1.emit_u8(4);
    m1.emit_u8(LLOAD_1);
    m1.emit_u8(LADD);
    m1.emit_u8(LSTORE);
    m1.emit_u8(4);
    m1.emit_u8(IINC);
    m1.emit_u8(3);
    m1.emit_u8(1);
    m1.emit_jump(GOTO, loop_hdr);

    m1.bind_label(loop_exit);
    let try_start_pc = m1.current_pc();
    let _ = try_start;
    m1.emit_u8(ILOAD_0);
    m1.emit_tableswitch(0, 1, sw_def, &[sw_case0, sw_case1]);

    m1.bind_label(sw_case0);
    m1.emit_u8(LLOAD);
    m1.emit_u8(4);
    m1.emit_u8(L2I);
    m1.emit_u8(IRETURN);

    m1.bind_label(sw_case1);
    m1.emit_u8(LLOAD);
    m1.emit_u8(4);
    m1.emit_u8(L2I);
    m1.emit_u8(ICONST_1);
    m1.emit_u8(IADD);
    m1.emit_u8(IRETURN);

    m1.bind_label(sw_def);
    let iae_cls = cw.cp.add_class("java/lang/IllegalArgumentException");
    let iae_init = cw
        .cp
        .add_methodref("java/lang/IllegalArgumentException", "<init>", "()V");
    m1.emit_u8(NEW);
    m1.emit_u16(iae_cls);
    m1.emit_u8(DUP);
    m1.emit_u8(INVOKESPECIAL);
    m1.emit_u16(iae_init);
    m1.emit_u8(ATHROW);
    let try_end_pc = m1.current_pc();
    let _ = try_end;

    m1.bind_label(catch_lbl);
    let handler_pc = m1.current_pc();
    m1.emit_u8(POP);
    m1.emit_u8(LLOAD);
    m1.emit_u8(4);
    m1.emit_u8(L2I);
    m1.emit_int_const(100);
    m1.emit_u8(IADD);
    m1.emit_u8(IRETURN);

    m1.exception_table.push(ExceptionHandler {
        start_pc: try_start_pc,
        end_pc: try_end_pc,
        handler_pc,
        catch_type: iae_cls,
    });
    cw.add_method(MethodWriter {
        access_flags: ACC_PUBLIC | ACC_STATIC,
        name: "branchLoopAndSwitch".to_string(),
        descriptor: "(IJ)I".to_string(),
        code: Some(m1),
        annotations: Vec::new(),
    });

    // public static String indyGreet(String s): Supplier<String> fn = () -> greet(s); return fn.get();
    let bsm_idx = cw.add_lambda_metafactory_bsm(
        "()Ljava/lang/Object;",
        MethodHandleKind::InvokeStatic,
        cfg_cls,
        "greet",
        "(Ljava/lang/String;)Ljava/lang/String;",
        false,
        "()Ljava/lang/String;",
    );
    let indy_idx = cw
        .cp
        .add_invoke_dynamic(bsm_idx, "get", "(Ljava/lang/String;)Ljava/util/function/Supplier;");
    let sup_get = cw
        .cp
        .add_interface_methodref("java/util/function/Supplier", "get", "()Ljava/lang/Object;");
    let str_cls = cw.cp.add_class("java/lang/String");
    let mut indy_code = CodeWriter::with_auto_frames();
    indy_code.emit_aload(0);
    indy_code.emit_invokedynamic(indy_idx);
    indy_code.emit_u8(INVOKEINTERFACE);
    indy_code.emit_u16(sup_get);
    indy_code.emit_u8(1);
    indy_code.emit_u8(0);
    indy_code.emit_u8(CHECKCAST);
    indy_code.emit_u16(str_cls);
    indy_code.emit_u8(ARETURN);
    cw.add_method(MethodWriter {
        access_flags: ACC_PUBLIC | ACC_STATIC,
        name: "indyGreet".to_string(),
        descriptor: "(Ljava/lang/String;)Ljava/lang/String;".to_string(),
        code: Some(indy_code),
        annotations: Vec::new(),
    });

    let cfg_bytes = cw.finish().unwrap();
    let cfg_path = tmp.join("dev/fabricrs/test/CfgAndIndy.class");
    fs::create_dir_all(cfg_path.parent().unwrap()).unwrap();
    fs::write(&cfg_path, cfg_bytes).unwrap();

    // 2. Generics Signature + InnerClasses + NestHost / NestMembers
    let outer_cls = "dev/fabricrs/test/GenericOuter";
    let inner_cls = "dev/fabricrs/test/GenericOuter$Inner";

    let mut ow = ClassWriter::new(outer_cls, "java/lang/Object", ACC_PUBLIC | ACC_SUPER, 21);
    ow.set_signature("<T:Ljava/lang/Object;>Ljava/lang/Object;");
    ow.add_nest_member(inner_cls);
    ow.add_inner_class(InnerClassEntry {
        inner_class: inner_cls.to_string(),
        outer_class: Some(outer_cls.to_string()),
        inner_name: Some("Inner".to_string()),
        access_flags: ACC_PUBLIC | ACC_STATIC,
    });
    ow.add_field_with_signature(
        FieldWriter {
            access_flags: ACC_PRIVATE | ACC_FINAL,
            name: "secretVal".to_string(),
            descriptor: "Ljava/lang/Object;".to_string(),
        },
        "TT;",
    );
    let obj_init = ow.cp.add_methodref("java/lang/Object", "<init>", "()V");
    let secret_fref = ow.cp.add_fieldref(outer_cls, "secretVal", "Ljava/lang/Object;");
    let mut o_init = CodeWriter::with_auto_frames();
    o_init.emit_aload(0);
    o_init.emit_u8(INVOKESPECIAL);
    o_init.emit_u16(obj_init);
    o_init.emit_aload(0);
    o_init.emit_aload(1);
    o_init.emit_u8(PUTFIELD);
    o_init.emit_u16(secret_fref);
    o_init.emit_u8(RETURN);
    ow.add_method_with_signature(
        MethodWriter {
            access_flags: ACC_PUBLIC,
            name: "<init>".to_string(),
            descriptor: "(Ljava/lang/Object;)V".to_string(),
            code: Some(o_init),
            annotations: Vec::new(),
        },
        "(TT;)V",
    );
    let outer_bytes = ow.finish().unwrap();
    let outer_path = tmp.join("dev/fabricrs/test/GenericOuter.class");
    fs::write(&outer_path, outer_bytes).unwrap();

    let mut iw = ClassWriter::new(inner_cls, "java/lang/Object", ACC_PUBLIC | ACC_SUPER, 21);
    iw.set_nest_host(outer_cls);
    iw.add_inner_class(InnerClassEntry {
        inner_class: inner_cls.to_string(),
        outer_class: Some(outer_cls.to_string()),
        inner_name: Some("Inner".to_string()),
        access_flags: ACC_PUBLIC | ACC_STATIC,
    });
    let read_fref = iw.cp.add_fieldref(outer_cls, "secretVal", "Ljava/lang/Object;");
    let mut read_m = CodeWriter::with_auto_frames();
    read_m.emit_aload(0);
    read_m.emit_u8(GETFIELD);
    read_m.emit_u16(read_fref);
    read_m.emit_u8(ARETURN);
    iw.add_method_with_signature(
        MethodWriter {
            access_flags: ACC_PUBLIC | ACC_STATIC,
            name: "readSecret".to_string(),
            descriptor: "(Ldev/fabricrs/test/GenericOuter;)Ljava/lang/Object;".to_string(),
            code: Some(read_m),
            annotations: Vec::new(),
        },
        "<T:Ljava/lang/Object;>(Ldev/fabricrs/test/GenericOuter<TT;>;)TT;",
    );
    let inner_bytes = iw.finish().unwrap();
    let inner_path = tmp.join("dev/fabricrs/test/GenericOuter$Inner.class");
    fs::write(&inner_path, inner_bytes).unwrap();

    // Check javap shows attributes
    let javap_outer = Command::new("javap")
        .args(["-v", outer_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(javap_outer.status.success());
    let javap_txt = String::from_utf8_lossy(&javap_outer.stdout);
    assert!(javap_txt.contains("Signature:"), "Expected Signature attribute in javap");
    assert!(javap_txt.contains("InnerClasses:"), "Expected InnerClasses attribute in javap");
    assert!(javap_txt.contains("NestMembers:"), "Expected NestMembers attribute in javap");

    let javap_cfg = Command::new("javap")
        .args(["-v", cfg_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(javap_cfg.status.success());
    assert!(String::from_utf8_lossy(&javap_cfg.stdout).contains("BootstrapMethods:"));

    let harness = tmp.join("AdvVerify.java");
    fs::write(
        &harness,
        r#"import dev.fabricrs.test.CfgAndIndy;
import dev.fabricrs.test.GenericOuter;
public class AdvVerify {
    public static void main(String[] args) throws Exception {
        int a = CfgAndIndy.branchLoopAndSwitch(1, 10L); // 7 + 10 + 1 = 18
        int b = CfgAndIndy.branchLoopAndSwitch(2, 5L);  // 7 + 10 + 100 = 117
        String g = CfgAndIndy.indyGreet("flr");
        GenericOuter<String> box = new GenericOuter<>("nest_secret");
        Object sec = GenericOuter.Inner.readSecret(box);
        if (a != 18) throw new AssertionError("expected 18 got " + a);
        if (b != 117) throw new AssertionError("expected 117 got " + b);
        if (!"hi:flr".equals(g)) throw new AssertionError("expected hi:flr got " + g);
        if (!"nest_secret".equals(sec)) throw new AssertionError("expected nest_secret got " + sec);
        if (GenericOuter.class.getTypeParameters().length != 1) throw new AssertionError("missing type param");
        System.out.println("ADV_JVM_VERIFY_OK");
    }
}"#,
    )
    .unwrap();

    let javac = Command::new("javac")
        .args(["-cp", tmp.to_str().unwrap(), harness.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        javac.status.success(),
        "javac failed: {}",
        String::from_utf8_lossy(&javac.stderr)
    );

    let java = Command::new("java")
        .args(["-Xverify:all", "-cp", tmp.to_str().unwrap(), "AdvVerify"])
        .output()
        .unwrap();
    assert!(
        java.status.success(),
        "java -Xverify:all failed: {}\n{}",
        String::from_utf8_lossy(&java.stdout),
        String::from_utf8_lossy(&java.stderr)
    );
    assert!(String::from_utf8_lossy(&java.stdout).contains("ADV_JVM_VERIFY_OK"));
}

#[test]
fn jvm_native_bridge_cleaner_and_default_methods_work() {
    use fabric_rs_codegen::bootstrap_gen::{bridge_class_name, generate_native_bridge};

    if Command::new("javac").arg("-version").output().is_err()
        || Command::new("java").arg("-version").output().is_err()
    {
        return;
    }

    let tmp = std::env::temp_dir().join(format!("flr_bridge_cleaner_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let clean_id = "bridge_gc";
    let bridge_bytes = generate_native_bridge(clean_id, 21).unwrap();
    let bridge_path = tmp.join(format!("{}.class", bridge_class_name(clean_id)));
    fs::create_dir_all(bridge_path.parent().unwrap()).unwrap();
    fs::write(&bridge_path, &bridge_bytes).unwrap();

    // Compile a zero-dependency JNI cdylib implementing NativeBridge native methods
    let rust_src = tmp.join("probe_jni.rs");
    fs::write(
        &rust_src,
        r#"
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

static DROPPED_COUNT: AtomicU32 = AtomicU32::new(0);
static LAST_DROPPED_PTR: AtomicI64 = AtomicI64::new(0);
static INVOKED_COUNT: AtomicU32 = AtomicU32::new(0);

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_fabricrs_mod_1bridge_1gc_NativeBridge_invokeNativeClosure(
    _env: *mut c_void,
    _cls: *mut c_void,
    ptr: i64,
    _proxy: *mut c_void,
    _method: *mut c_void,
    _args: *mut c_void,
) -> *mut c_void {
    if ptr != 0 {
        INVOKED_COUNT.fetch_add(1, Ordering::SeqCst);
    }
    std::ptr::null_mut()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_fabricrs_mod_1bridge_1gc_NativeBridge_nativeDropClosure(
    _env: *mut c_void,
    _cls: *mut c_void,
    ptr: i64,
) {
    if ptr != 0 {
        LAST_DROPPED_PTR.store(ptr, Ordering::SeqCst);
        DROPPED_COUNT.fetch_add(1, Ordering::SeqCst);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_BridgeVerify_droppedCount(_env: *mut c_void, _cls: *mut c_void) -> i32 {
    DROPPED_COUNT.load(Ordering::SeqCst) as i32
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_BridgeVerify_lastDroppedPtr(_env: *mut c_void, _cls: *mut c_void) -> i64 {
    LAST_DROPPED_PTR.load(Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_BridgeVerify_invokedCount(_env: *mut c_void, _cls: *mut c_void) -> i32 {
    INVOKED_COUNT.load(Ordering::SeqCst) as i32
}
"#,
    )
    .unwrap();

    let lib_ext = if cfg!(target_os = "windows") {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let lib_path = tmp.join(format!("libprobe_jni.{lib_ext}"));
    let rustc = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "cdylib"])
        .arg(&rust_src)
        .arg("-o")
        .arg(&lib_path)
        .output()
        .unwrap();
    assert!(
        rustc.status.success(),
        "rustc probe_jni failed: {}",
        String::from_utf8_lossy(&rustc.stderr)
    );

    let java_src = tmp.join("BridgeVerify.java");
    fs::write(
        &java_src,
        r#"import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Proxy;
import dev.fabricrs.mod_bridge_gc.NativeBridge;

public class BridgeVerify {
    public interface ProbeApi {
        default String greet() { return "default-ok"; }
        Object ping();
    }

    static native int droppedCount();
    static native long lastDroppedPtr();
    static native int invokedCount();

    static ProbeApi makeProxy(long ptr) {
        InvocationHandler h = new NativeBridge(ptr);
        return (ProbeApi) Proxy.newProxyInstance(
            ProbeApi.class.getClassLoader(),
            new Class<?>[] { ProbeApi.class },
            h
        );
    }

    public static void main(String[] args) throws Exception {
        System.load(args[0]);
        ProbeApi api = makeProxy(0x1234ABCDEFL);
        if (!"default-ok".equals(api.greet())) {
            throw new AssertionError("InvocationHandler.invokeDefault failed");
        }
        api.ping();
        if (invokedCount() != 1) {
            throw new AssertionError("expected invokedCount=1 got " + invokedCount());
        }
        api = null;
        for (int i = 0; i < 60 && droppedCount() == 0; i++) {
            System.gc();
            Thread.sleep(25);
        }
        if (droppedCount() != 1 || lastDroppedPtr() != 0x1234ABCDEFL) {
            throw new AssertionError("Cleaner did not drop NativeBridge closure: count="
                + droppedCount() + " ptr=" + Long.toHexString(lastDroppedPtr()));
        }
        System.out.println("BRIDGE_CLEANER_VERIFY_OK");
    }
}"#,
    )
    .unwrap();

    let javac = Command::new("javac")
        .args(["-cp", tmp.to_str().unwrap(), java_src.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        javac.status.success(),
        "javac BridgeVerify failed: {}",
        String::from_utf8_lossy(&javac.stderr)
    );

    let java = Command::new("java")
        .args(["-Xverify:all", "-cp", tmp.to_str().unwrap(), "BridgeVerify"])
        .arg(&lib_path)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&tmp);
    assert!(
        java.status.success(),
        "java -Xverify:all BridgeVerify failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&java.stdout),
        String::from_utf8_lossy(&java.stderr)
    );
    assert!(String::from_utf8_lossy(&java.stdout).contains("BRIDGE_CLEANER_VERIFY_OK"));
}
