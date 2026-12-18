# SPDX-License-Identifier: GPL-2.0-only
"""Negative controls grouped by reporting site in the pinned script."""
from cases import case, patch, tree


def controls():
    # Map each test to the particular sites that the near miss must avoid.
    fixtures = {item[0]: item for item in tree()}
    for lines, key, data in [
        ("2566", "relative", b"Subject: [PATCH] test: Update example\n\nChange include/linux/example.h.\n---\n" + patch("int x;")),
        ("2925", "normal", patch("int a;")),
        ("2949", "maintained", patch("int value;")),
        ("3796 3804", "compat", patch('compatible = "demo,example";', "arch/sample.dts")),
        ("3860", "spdx-valid", patch("// SPDX-License-Identifier: GPL-2.0-only", start=1)),
        ("6006", "asm-arch-x86", patch("#include <asm/time.h>", "arch/x86/foo.h")),
        ("6009", "asm-drivers", patch("#include <linux/example.h>", "drivers/hello.c")),
    ]:
        _, args, _, *rest = fixtures["tree-" + key]
        yield lines, ("near-tree-" + key, args, data, *rest)

    author = "Dev Tester <dev@example.org>"
    name = "Second Author <other@example.org>"
    prefix = f"From: {author}\nSubject: [PATCH] test: Update sample\nContent-Type: text/plain; charset=\"UTF-8\"\n\n"
    body = ("Explain why this change matters in the café.\n\n"
            "Link: https://lore.kernel.org/example\n"
            "Fixes: 123456789abc (\"test: Previous change\")\n"
            f"Reported-by: {name}\nCloses: https://example.org/test/1\n"
            "Cc: stable@vger.kernel.org # 6.1+\n"
            f"Co-developed-by: {name}\nSigned-off-by: {name}\n"
            f"Signed-off-by: {author}\n---\n")
    lines = ("2989 3000 3069 3100 3103 3111 3119 3128 3139 3148 3159 3169 3194 3213 3226 "
             "3235 3239 3242 3245 3253 3256 3305 3316 3322 3351 3366 3369 3380 3387 3397 "
             "3470 3479 3519 3543 7888 7894 7908 7911 7914 7917 7920")
    yield lines, case("near-email", (prefix + body).encode() + patch("int value;"))
    yield "3491 3499", case("near-file-change", b" MAINTAINERS | 1 +\n" + patch("foo", "Documentation/devicetree/bindings/example.yaml").replace(b"--- a/", b"new file mode 100644\n--- a/"))
    yield "3010", case("near-script-mode", b"diff --git a/scripts/test.sh b/scripts/test.sh\nnew file mode 100755\n")
    yield "3589", case("near-no-commit", (prefix + "See the preceding patch.\n\nSigned-off-by: " + author + "\n---\n").encode() + patch("int value;"))
    for lines, filename, text in [
        ("2930", "arch/x86/include/asm/test.h", "int x;"),
        ("2966", "include/dt-bindings/a.h", "/* SPDX-License-Identifier: (GPL-2.0-only OR BSD-2-Clause) */"),
        ("3728", "Kconfig", 'config TEST\n\tbool "Test configuration"\n\thelp\n\t  First\n\t  Second\n\t  Third\n\t  Fourth\n'),
        ("3738 3757 3761 3766", "MAINTAINERS", "M:\tDev Tester <dev@example.org>\nF:\ta\nF:\tb\nX:\tc"),
        ("3817", "arch/test.dts", 'phy-mode = "rgmii-id";\n'),
        ("3849 3855 3896 3904", "kernel/file.c", "// SPDX-License-Identifier: GPL-2.0-only\n/* SPDX-FileCopyrightText: Example */"),
        ("3867", "Documentation/devicetree/bindings/example.yaml", "# SPDX-License-Identifier: (GPL-2.0-only OR BSD-2-Clause)"),
        ("3876", "include/dt-bindings/sample.h", "/* SPDX-License-Identifier: (GPL-2.0-only OR BSD-2-Clause) */"),
        ("3984", "arch/test.S", "SYM_FUNC_START(entry_point)"),
        ("4662 4666", "include/uapi/sample.h", "#include <linux/sample.h>"),
        ("6798", "arch/arm/include/asm/barrier.h", "__smp_mb();"),
        ("7239", "include/linux/example.h", "void alpha(int n);"),
        ("7641 7644", "kernel/file.c", "in_atomic();"),
        ("7671", "kernel/rcu/example.c", "rcu_read_lock_trace();"),
        ("7682", "drivers/base/core.c", "lockdep_set_novalidate_class(lock);"),
    ]:
        yield lines, case("near-path-" + lines.split()[0], patch(text, filename, 1))
    for lines, key, data, args in [
        ("4617", "type", "anything();", "--debug=type=1"),
        ("4620", "not-type", "struct abc", "--debug=type=2"),
        ("4628", "attr", "anything();", "--debug=attr=1"),
        ("4631", "not-attr", "const", "--debug=attr=2"),
        ("4673", "line-comment", "// allowed line comment", "--strict"),
        ("5406", "math", "ret = x+y;", "--no-strict"),
    ]:
        yield lines, case("near-" + key, patch(data), args)
    for lines, key, text in [
        ("3505 3654 3661 3974 7883", "hunk", "int i;"),
        ("3575 3627 3639 3678 3885", "comments", "/* The address of the sample\n * can be found in another file.\n */"),
        ("3967", "length", "x" * 100),
        ("3997 4007 4048 4233", "indent", "\tint value;"),
        ("4020 4032 4076 4095", "continuations", "\tret = calculate(a,\n\t\t\tb);\n\tif (a &&\n\t    b)\n\t\tx = (int)val;"),
        ("4109 4118 4141", "multiline", "/*\n * Explain this.\n */"),
        ("4160 4171 4218", "empty-lines", "void foo(void)\n{\n\tint x;\n\n\tact(x);\n}\n\nvoid bar(void);"),
        ("4245 4269 4280", "else-break", "\tif (a)\n\t\tact(a);\n\telse\n\t\tother();"),
        ("4290 4296", "markers", "/* Revision notes */\nstatic int __init start(void);"),
        ("4398 4411", "cases", "\tswitch (a) {\n\tcase 0:\n\t\tbreak;\n\t}"),
        ("4433 4443 4546", "conditional", "\tif (x) {\n\t\tfoo();\n\t\tbar();\n\t}"),
        ("4573 4586", "expression", "a = b;\nvalue = ptr->field;"),
        ("4601 4753 4770", "types", "unsigned int value;\nunsigned long counter;"),
        ("4640", "assign-brace", "int values[] = {\n\t3,\n};"),
        ("4727", "export", "int count;\nEXPORT_SYMBOL(count);"),
        ("4734 4742", "initializer", "int stored = 1;\nstatic int val;"),
        ("4779 4786 4795 4804 4807 4816 4826", "constants", 'static const char * const names[] = { "test" };\nstatic const char value[] = "abc";\nconst int * const ptr;'),
        ("4836", "array-size", "n = ARRAY_SIZE(buf);"),
        ("4846 5003 5684", "args", "void foo(void)\n{\n\tact();\n}"),
        ("4860 5067 5086 5093 5100 5107", "callback", "typedef void (*callback)(int value);\nint (*func)(int x);"),
        ("4880 4907", "pointer", "char **name;\nname = (char **)pointer;"),
        ("4924 4930", "build-bug", "BUILD_BUG_ON(size);\nWARN_ON_ONCE(invalid);"),
        ("4936 4942 4958 4968 4974", "printk", 'pr_info_ratelimited("ok\\n");\ndev_err(dev, "bad\\n");'),
        ("4982 4990 5735", "errno", "return -EOPNOTSUPP;"),
        ("5022 5039", "struct", "struct foo {\n\tint a;\n};"),
        ("5126 5161 5264 5282 5297 5304 5333 5345 5358 5366 5373 5392 5399 5420 5453 5483 5493 5516 5534 5544 5552 5563 5573 5742", "operators", "\tif (!x && ptr->n) {\n\t\tf(&a[i], b + c);\n\t\ti++;\n\t} else {\n\t\t--i;\n\t\tx = y ? a : b;\n\t}\ncase 1:"),
        ("5586 5598 5628 5697", "parens", "call(&obj->lock);\nptr->fn();\nif (a == b)\n\tact();"),
        ("5640 5655 5667 5671", "return", "out:\n\tfoo();\n\tbar();\n\treturn val;"),
        ("5715 5794 5869", "if", "\tif (val == 0 || (ret = ACQUIRE_ERR(name, &lock)))\n\t\treturn ret;"),
        ("5840 5878 5884 5895 5903 5929", "branches", "do {\n\tif (x) {\n\t\tone();\n\t\ttwo();\n\t} else {\n\t\tthree();\n\t\tfour();\n\t}\n} while (active);\ncase 0: return 1;"),
        ("5978", "names", "int frame_size;\nint range_mA;\nint SetPageDirty;"),
        ("5987 6109 6112 6172 6186 6218 6222 6230", "macro-loop", "#define BOTH(a, b) do { \\\n\tuse(a); \\\n\tuse(b); \\\n} while (0)"),
        ("6115 6148 6155 6161", "macro-args", "#define VALUE(x, y) ((x) + (y) + sizeof(x))"),
        ("6288 6292 6344 6352 6357 6364", "arms", "\tif (ok) {\n\t\tstart();\n\t\tfinish();\n\t} else {\n\t\tcleanup();\n\t\treturn;\n\t}"),
        ("6374", "volatile", 'asm volatile ("nop");'),
        ("6385 6413 6425 6433 6442 6453 6466 6503", "strings", 'void sample(void)\n{\n\tpr_info("%s: value " FORMAT "\\n", __func__, result);\n}'),
        ("6484 6490 6496 6599", "format", 'pr_info("%lld %zu 0x%x\\n", x, size, val);'),
        ("6509 6515", "ifdef", "#if CONFIG_TEST\nrun();\n#endif"),
        ("6525", "free", "if (p)\n\tkfree(q);"),
        ("6565 6574 6583", "logging", 'p = kmalloc(n, __GFP_NOWARN);\nif (!p)\n\tpr_warn("failure\\n");\n'),
        ("6613 6623", "mask", "value = (flags & MASK) >> 1;\nif (!p)\n\treturn;"),
        ("6638 6641 6655 6666 6681", "init", "static const int value __initconst;\nstatic struct foo bar __initdata;\nint count __read_mostly;"),
        ("6694 6707 6711 6720", "delay", "x = htons(1);\nudelay(9);\nmsleep(20);"),
        ("6727 6733", "time", "if (time_after(jiffies, then))\n\treturn;\nif (time_after64(get_jiffies_64(), now))\n\treturn;"),
        ("6746 6827", "arch", "#ifdef CONFIG_X86\n#endif"),
        ("6760 6787 6805 6813 6821", "sync", "/* Protects state */\nspinlock_t lock;\n/* Matches writer */\nsmp_mb();\n/* Has waiters */\nwaitqueue_active(q);\n/* Read a sample */\nval = data_race(val);\n/* Caller serializes access */\ncontext_unsafe(op());\n"),
        ("6833 6841 6849 6856", "storage", "static inline int get(void)\n{\n\treturn 1;\n}"),
        ("6910 6924 6934 6949", "attribute", "static u32 state __maybe_unused;\nint val __aligned(4);"),
        ("6970 6979 6985 6994", "cast", "v = 1UL;\nn = sizeof(*p);\nspinlock_t lock;"),
        ("7003", "seq", 'seq_printf(s, "%d", val);'),
        ("7044 7061", "ptr", 'pr_info("ptr %p %pfw %p4chR", p, q, r);'),
        ("7077 7080", "memset", "memset(buf, 0, sizeof(buf));"),
        ("7128 7134 7140 7146 7155", "copy", 'strscpy(dst, src);\nethtool_sprintf(&buf, "item %d", index);'),
        ("7182 7195 7199", "range", "a = min_t(int, x, y);\nusleep_range(10, 20);"),
        ("7214 7230", "sscanf", 'int n = sscanf(buf, "%d %x", &a, &b);'),
        ("7259 7264 7278 7286 7298 7322", "functions", "static int sample(int a,\n\t\t  int b)\n{\n\treturn a + b;\n}"),
        ("7339 7347 7366 7398 7413 7419", "allocation", "p = kmalloc_obj(*p, GFP_KERNEL);\nq = krealloc(p, len, GFP_KERNEL);\narr = kcalloc(n, sizeof(*arr), GFP_KERNEL);"),
        ("7425 7438 7447 7454", "enabled", "#define MASK BIT(3)\n#if IS_ENABLED(CONFIG_FOO)\nact();\n#endif"),
        ("7476 7490", "fallthrough", "case 1:\n\tfallthrough;\ndefault:\n\tbreak;"),
        ("7496 7505 7511 7533", "builtins", "if (enabled)\n\tlog(__func__);"),
        ("7544 7550 7556 7562 7570", "apis", "sema_init(&sem, 1);\nkstrtol(buf, 0, &val);\ndevice_initcall(init);\nlockdep_assert_held(&lock);\np = kmap_local_page(page);"),
        ("7579 7594 7600", "cpu", "static const struct file_operations ops;\nint table[NR_CPUS];"),
        ("7607 7615 7634", "likely", 'if (likely(rc > 0))\n\treturn sysfs_emit(buf, "ok\\n");'),
        ("7625", "flexible", "struct foo {\n\tint len;\n\tchar bytes[];\n};"),
        ("7689 7779 7783 7794", "permissions", 'debugfs_create_u8("foo", 0644, dir, &val);\nmodule_param(flag, bool, 0);'),
        ("7707 7715 7723 7742 7745", "device-attr", "DEVICE_ATTR_RW(foo);\nDEVICE_ATTR_RO(status);\nDEVICE_ATTR_WO(change);"),
        ("7814 7818 7828", "license", 'MODULE_LICENSE("GPL");\n.extra1 = SYSCTL_ZERO,'),
        ("7853 7859", "sentinel", "static const struct pci_device_id ids[] = {\n\t{ 1, 2 },\n\t{ },\n};\nint *p __free(kfree) = NULL;"),
    ]:
        yield lines, case("near-" + key, patch(text))
    yield "7332", case("near-setup", patch('__setup("demo=", set_value);') + patch("\tdemo=\tTest", "Documentation/admin-guide/kernel-parameters.txt"))
