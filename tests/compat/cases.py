# SPDX-License-Identifier: GPL-2.0-only
"""Additional differential probes, grouped by the rule families they exercise."""
from compare import CASES, CLEAN, HIDDEN, SHOW


def patch(text, path="kernel/sample.c", start=10, context=""):
    rows = text.split("\n")
    head = (f"diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n"
            f"@@ -{start},0 +{start},{len(rows)} @@{context}\n")
    return (head + "".join(f"+{line}\n" for line in rows)).encode()


def case(name, data=b"", options="--strict --fix", *, extra=None, git=False, env=None):
    return (name, (SHOW + " " + options + " -").split(), data, extra or {}, git, env or {})


def cli():
    for name, options in {
        "aliases": "-NOtree -q -v -noVerbose --showtypes",
        "case-flags": "--NO-TREE --SHOW-TYPES --STRICT --NoStrict",
        "plus": "+q --no-tree",
        "invalid-short": "-qq -qv --bogus --help",
        "invalid-int": "--tab-size=xyz",
        "missing-int": "--tab-size",
        "missing-value": "--ignore=",
        "no-arg": "--show-types=1",
        "debug-value": "--debug type",
        "debug-key": "--no-tree --debug=fake=1",
        "legacy-color": "-nocolor --no-tree --show-types",
        "zero-color": "--color=0 --no-tree",
        "bare-color": "--color --no-tree --emacs",
        "line-size": "--no-tree --max-line-length 8 --tab-size=4",
        "custom-help": "--tab-size=4 --codespellfile=custom.txt --max-line-length=77 --min-conf-desc-length=1 --kconfig-prefix=CFG_ --version",
        "pipeline": "--no-tree --terse --showfile --show-types --no-summary",
        "negated": "--no-tree --no-signoff --no-fixes-tag --no-patch --no-showfile --no-subjective --nocolor --nouserSpace --no-fix --no-fix-inplace",
        "repeat-filter": "--no-tree --types split_string --types NEEDLESS_IF --ignore SPLIT_STRING",
        "custom-types": "--no-tree --typedefsfile=defs.txt --debug=type=1",
        "debug-values": "--no-tree --debug values=1",
        "debug-trace": "--no-tree --debug values=2",
        "debug-possible": "--no-tree --debug possible=3",
        "mixed-order": "clean.patch --no-tree --show-types demo.patch",
        "double-dash": "--no-tree -- --example.patch",
        "disabled-spell": "--no-tree --codespell --codespellfile=no-such-file",
        "config-words": "--no-tree --no-terse --show-types",
        "git-bad": "--no-tree --git no-such-revision",
        "git-no-result": "--no-tree --git HEAD..HEAD",
        "git-multi": "--no-tree --git HEAD~1 HEAD",
    }.items():
        extra = {"defs.txt": b"identifier_t\nbad entry\n#skip\n", "--example.patch": HIDDEN}
        if name == "config-words":
            extra[".checkpatch.conf"] = b"   # hello \n --terse   --ignore NEEDLESS_IF  # comment\n"
        yield (name, options.split(), HIDDEN, extra, name.startswith("git-"), {})


def mail():
    author = "From: Dev Tester <dev@example.com>\nSubject: [PATCH] test: Change value\n\n"
    sob = "Signed-off-by: Dev Tester <dev@example.com>"
    for name, body in {
        "good": "Reason for changing the value.\n\n" + sob,
        "no-desc": sob,
        "tags": "Change-Id: I123abc\nLink: foo\nBug: https://example.org\nv2: http://example.org\n#drop\n" + sob,
        "nominal": "Description\n\nSigned-off-by: Someone Else <me@example.org>",
        "wrong-name": "Description\n\nSigned-off-by: Developer <dev@example.com>",
        "wrong-address": "Description\n\nSigned-off-by: Dev Tester <else@example.com>",
        "subaddress": "Description\n\nSigned-off-by: Dev Tester <dev+list@example.com>",
        "comment": "Description\n\n" + sob + " (v2)",
        "styles": "Description\n\nsigned-OFF-BY:Dev Tester <dev@example.com>\n" + sob,
        "duplicate": "Description\n\n" + sob + "\n" + sob,
        "typo": "Description\n\nSined-off-by: Dev Tester <dev@example.com>\nVerifed-by: User <u@example.com>\n" + sob,
        "coauthor": "Description\n\nCo-developed-by: Dev Tester <dev@example.com>\nAcked-by: A <a@example.com>\n" + sob,
        "bad-pair": "Description\n\nCo-developed-by: Another <u@example.com>\n" + sob,
        "stable": "Description\n\nCc: Stable 6.1 <stable@vger.kernel.org> [v2]\n" + sob,
        "reported": "Description\n\nReported-by: Foo <foo@bar.com>\n" + sob,
        "bad-email": "Description\n\nSigned-off-by: Nobody",
        "unknown-commit": "This fixes commit DEADBEEF.\nFixes: abc123 (foo)\n" + sob,
        "git-description": "Mention commit 123456789abc (\"The old title\").\n" + sob,
        "wrapped-commit": "Revert commit\nabcdef012345 (bad title).\n" + sob,
        "missing-fixes": "UBSAN: Bad value in driver.\n" + sob,
        "bad-divider": "Description\n--- long\n" + sob,
        "long": "This is a " + "very " * 20 + "long sentence.\n" + sob,
        "placeholders": "BLURB HERE\nSUBJECT HERE\n" + sob,
        "lore": "Link: https://lkml.org/lkml/test\n" + sob,
        "repeated": "The the code contains an user typo and a a letter.\n" + sob,
        "diff": "Sample diff\n--- a/demo\n+++ b/demo\n" + sob,
    }.items():
        data = (author + body + "\n---\n").encode() + CLEAN
        yield case("mail-" + name, data)
    yield case("subject-tool", (author.replace("Change value", "Fix checkpatch warnings") + "Changed.\n" + sob + "\n---\n").encode() + CLEAN)
    yield case("mime", ("From: =?UTF-8?Q?=C3=89va_Test?= <dev@example.com>\n\nDescription\n\nSigned-off-by: Éva Test <dev@example.com>\n---\n").encode() + CLEAN)


def files():
    for name, path, source, start in [
        ("kconfig", "drivers/Kconfig", 'config FOO\n\tbool "Foo"\n\thelp\n\t  Short\n\nconfig BAR', 7),
        ("kconfig-good", "Kconfig", 'config BAR\n\ttristate "Help"\n\thelp\n\t  A\n\t  B\n\t  C\n\t  D', 1),
        ("maintainers-order", "MAINTAINERS", "F: z\nF:\ta\nM: Alex\nZ: unknown\nX:\tz\nX:\ta", 1),
        ("rgmii", "arch/example.dts", 'phy-mode = "rgmii";', 20),
        ("rgmii-ok", "arch/example.dtsi", '/* PCB delays */\nphy-mode = "rgmii-rxid";', 30),
        ("spdx-c", "test.c", "/* SPDX-License-Identifier: GPL-2.0 */\nint i;", 1),
        ("spdx-h", "test.h", "// SPDX-License-Identifier: GPL-2.0\nint j;", 1),
        ("spdx-rust", "sample.rs", "fn main() {}", 1),
        ("spdx-script", "script.sh", "#!/bin/bash\necho test", 1),
        ("spdx-yaml", "Documentation/devicetree/bindings/test.yaml", "# SPDX-License-Identifier: BSD-2-Clause", 1),
        ("spdx-bindings", "include/dt-bindings/test.h", "/* SPDX-License-Identifier: MIT */", 1),
        ("spdx-moved", "test.h", "/* SPDX-License-Identifier: MIT */\n/* SPDX-Bad: test */", 3),
        ("emb-filename", "kernel/test.c", "/* kernel/test.c */", 5),
        ("assembly", "entry.S", "SYM_FUNC_START(.Llabel)", 5),
        ("uapi", "include/uapi/demo.h", "#include <uapi/asm/path.h>\n#include <linux//demo.h>", 8),
        ("modified-asm", "include/asm/foo.h", "int foo;", 8),
        ("fsf", "notes.txt", "Write to the Free Software Foundation.", 1),
        ("oversize", "demo.c", "/* " + "x"*105 + " */\n" + 'char *x = "' + "y"*107 + '";', 3),
        ("oversize-ok", "demo.c", 'pr_info("' + "x"*110 + '");\n/* https://example.org/' + "y"*100 + ' */', 9),
        ("multi-blank", "test.c", "}\nint i;\n\n\n\nint x;", 20),
        ("invalid-indent", "test.c", "        int i;  \n  \tint j;\n\t  return 1;", 18),
        ("comment-style", "test.c", "/* note\nother text */\n/* next\n* more\n */", 2),
        ("comma-indent", "test.c", "\tret = compute(x,\n\t y);\n\tdo_something(a,\n\t\t   b);", 2),
        ("continuations", "test.c", "\tvalue\n\t\t= other;\n\tif (foo\n\t    && bar)\n\t\treturn;", 2),
        ("typos", "test.c", "/* Recieve teh adress and the the address. */", 10),
        ("non-ascii", "test.c", "/* UTF-8 字 é teh value */\n\tpr_info(\"δ\");", 8),
    ]:
        yield case(name, patch(source, path, start))
    yield case("broken-diff", CLEAN.replace(b"+return 1;", b"bad\n+return 1;"))
    yield case("invalid-encoding", CLEAN.replace(b"+return 1;", b"+/* bad \xff */  "))
    yield case("missing-newline", CLEAN + b"\\ No newline at end of file\n")
    yield case("rename", b"diff --git a/old b/new\nrename from old\nrename to new\n")
    yield case("permissions", b"diff --git a/f.c b/f.c\nnew file mode 100755\n")
    yield case("dt-split", patch("test", "include/dt-bindings/a.h") + patch("test", "drivers/example.c"))
    yield case("dt-schema", b"diff --git a/old.txt b/Documentation/devicetree/bindings/foo.txt\nnew file mode 100644\n")
    yield case("c99", patch("\treturn 0; // code"), "--ignore C99_COMMENT_TOLERANCE --fix")
    yield case("spdx-cxx", patch("// SPDX-License-Identifier: MIT", "file.h", 1), "--spdx-cxx-comments")


def operators():
    for n, sample in enumerate([
        "a=b+c;", "a+=b;", "i ++;", "f(a,b ,c);", "x= ! y;", "! foo;",
        "x = a?b:c;", "x->y = y -> foo;", "return a+ b;", "(*p)++;",
        "a = b = c;", "if(x&&y){", "a = b<<2 | 1;", "f ( a , b );",
        "unsigned int flag:1;", "int *x = *p;", "foo [ 1 ] = a [n];",
        "++ x;", "a = b * -c;", "c = (int) value;", "a = & foo;",
        "return foo(a,-1);", "a = x?:y;", "a = f(x, y );", "if (a) { b(); }",
        "a[i].f = b[0];", "a = b && c;", "x = *(p);", "p = (void *)ptr;",
    ]):
        for mode in ("--strict --fix", "--fix"):
            yield case(f"op-{n:02}-{'strict' if 'strict' in mode else 'normal'}", patch("\t" + sample), mode)


def all_cases():
    yield from CASES
    yield from cli()
    yield from mail()
    yield from files()
    yield from operators()
    yield from macros()
    yield from kernel()
    yield from calls()
    yield from api()
    yield from permissions()
    yield from regressions()
    yield from declarations()
    yield from controls()
    yield from metadata()
    yield from tree()
    yield from interface()
    from near import controls as negative_controls
    for _, fixture in negative_controls():
        yield fixture

def macros():
    for name, text in {
        "empty": "#define NOTHING\n#define UNUSED(foo)",
        "simple": "#define F(x) ((x) + 1)\n#define VAL -1\n#define CHAR 'X'",
        "value": "#define MASK (1U << 4) | 32",
        "bad": "#define BAD(a, b, c) a*b + a",
        "control": "#define MAYBE(x) if (x) return -EINVAL",
        "concat": "#define JOIN(name, y) int name ## _op(void) { return y; }",
        "multi": "#define BAD(x) f(x); g(x)",
        "multi-line": "#define FOO(n) \\\n\tfoo(n); \\\n\tbar(n);",
        "do-while": "#define RUN(x) do { run(x); } while (0);",
        "do-while-ok": "#define RUN(x) do { x = 1; act(); } while (0)",
        "do-while-return": "#define FOO(x) \\\n\tdo { \\\n\t\tif (x) \\\n\t\t\treturn; \\\n\t} while (0)",
        "args": "#define T(type, x, y, z, ...) ((x) + sizeof(x) + (y) + #y)",
        "concat-args": "#define ADD(x, y) x ## y ## x",
        "arg-exceptions": "#define CALL(x) (sizeof(x) + offsetof(x, a) + __builtin_expr(x) + do_call(x))",
        "unused": "#define FOO(abc, xyz, type) bar()",
        "semicolon": "#define GO() act();\n#define ZERO 0;",
        "trace": "#define TRACE_INCLUDE_PATH ../../foo/bar",
        "space": "#define BAD \\\t \n\ttext",
        "continuations": "int a = \\\n\tb + \\\n\tc;",
        "asm": "asm volatile (\"nop\" \\\n\t: : : );",
        "string": '#define BAD_FMT "abc" KERNEL_VERSION "def"',
        "loop": "#define FOR_ALL(it) for (it = head; it; it = it->next)",
        "splice": "#define ARG(x, \\\n\ty) ((x) + (x))",
    }.items():
        yield case("macro-" + name, patch(text))
    yield case("macro-linker", patch("#define PLACE(x) x + y", "arch/test/vmlinux.lds.h"))

def kernel():
    for name, text in {
        "delay": "udelay(3000);\nmsleep(15);",
        "delay-limit": "udelay(10);\nudelay(2000);\nmsleep(20);\nudelay(9);",
        "jiffies": "if (jiffies >= now)\n\treturn;\nif (delay == get_jiffies_64())\n\treturn;",
        "arch": "#ifdef  __i386__\n#elif  CONFIG_X\n#endif",
        "barrier": "smp_mb();\nvirt_store_release(&a, b);\n__smp_store_mb(a, b);\nwmb();",
        "sync": "waitqueue_active(q);\nval = data_race(x);\ncontext_unsafe(foo());",
        "lock": "struct mutex lock;\nspinlock_t lock;\nDEFINE_MUTEX(my_lock);",
        "comment": "/* protects x */\nstruct mutex lock;\n/* pair with writer */\nsmp_load_acquire(&x);\n",
        "spin": "struct spinlock lock;",
        "constant": "foo = __constant_htons(42);\nint x = __constant_cpu_to_le16(a);",
        "null": "if (p == NULL || q != NULL)\n\treturn;\nif (call(x) == NULL)\n\treturn;",
        "mask": "val = flags & mask >> 2;\nval = flags && mask >> 2;",
        "log": 'pr_err(KERN_WARNING "x\\n");\npr_cont("msg");\nprintk(KERN_CONT "x");',
        "promote": 'pr_info("a=%hu b=%#04hhx\\n", a, b);',
        "promote-multi": 'pr_info("x=%hhx "\n\t"val=%hd\\n", x, y);',
        "oom": 'p = kmalloc(n, GFP_KERNEL);\nif (!p)\n\tpr_err("out of memory\\n");\nreturn;',
        "init": "static __initdata int foo;\nstatic int __initdata bar[] = { 1 };",
        "init-struct": "static struct __initdata foo bar;\nstatic struct foo __initconst baz;",
        "init-const": "static const int x __initdata;\nstatic int y __initconst;",
        "init-combined": "static const __initdata int x = 0;\nstatic int __initconst y = 1;",
        "mostly": "static const int val __read_mostly;\nstatic const char *ptr __read_mostly;",
        "storage": "int static foo;\ninline static int get(void)\n{\n\treturn 0;\n}",
        "inline": "static int __inline__ foo(void)\n{\n\treturn 0;\n}",
        "attribute": "int a __attribute__((aligned(8), packed));",
        "attributes": "void f(void) __attribute__((format(printf, 1, 2), cold));",
        "unused": "int x __attribute__((__unused__));",
        "weak": "extern __weak int test_run(int val);",
        "types": "uint8_t x;\nint32_t y;\nuint64_t z;\n__int16_t v;",
        "cast": "a = (unsigned long long)123;\nb = (int)1UL;\nc = (long)0x10;",
        "sizeof": "a = sizeof x;\nb = sizeof(&x);\nc = sizeof *foo;",
        "seq": 'seq_printf(s, "hello %%\\n");\nseq_printf(s, "%s", s);',
        "camel": "int someValue;\nint someValue;\nint FlagValue;\nu32 *ptr = foo.BarName;",
        "camel-ok": "int kHz;\nint SetPageDirty;\nint ETHTOOL_LINK_MODE_Speed;\nint page_count;",
    }.items():
        yield case("kernel-" + name, patch(text))
    yield case("kernel-uapi", patch("uint8_t val;\n__inline__ int foo(void);", "include/uapi/sample.h"))
    yield case("kernel-user", patch("uint8_t val;\nudelay(3000);\nmsleep(1);", "tools/x.c"))

def calls():
    for name, source in {
        "printk": 'printk("value: %d", x);\nprintk(KERN_INFO "ok\\n");\nprintk(KERN_ERR "err\\n");',
        "fmt": 'pr_info("0x%d %Lu %Zd %Lf %Zi", x, y, z, a, b);',
        "fmt-esc": 'pr_info("%%Ld %%Zu 0x%x %%px\\n", x);',
        "fmt-ptr": 'pr_debug("flags %pF foo %px\\n", caller, foo);',
        "fmt-rust": 'pr_debug("ptr %pA\\n", p);',
        "fmt-pf": 'pr_debug("ptr %pf\\n", p);',
        "fmt-px": 'pr_err("address: %px %px\\n", p, q);',
        "fmt-4": 'pr_info("%p4cc %p4xx\\n", a, b);',
        "fmt-4-ok": 'pr_info("%p4chR %p4cb %pfw\\n", a, b, fwnode);',
        "fmt-multiline": 'pr_info("val %px "\n\t"error %pQ", p, q);',
        "fmt-percent": 'pr_info("0x%02lu %lld %08Zx\\n", a, b, c);',
        "strcpy": "strcpy(a, b);\nstrlcpy(a, b, n);\nstrncpy(a, b, n);",
        "strscpy": "strscpy(a, b);\nstrscpy_pad(a, b, n);",
        "memset": "memset(buffer, sizeof(buffer), 0);\nmemset(ptr, 0, 1);",
        "memset-nested": "memset(get(foo(a, b)), sizeof(x), 0x0);",
        "memset-ok": "memset(&state, 0, sizeof(state));",
        "disabled-eth": "memcpy(a, b, ETH_ALEN);\nmemcmp(a, b, ETH_ALEN);\nmemset(a, 0, ETH_ALEN);\nmemset(b, 0xff, ETH_ALEN);",
        "ethtool": 'ethtool_sprintf(&buf, name);\nethtool_sprintf(&buf, "%s", val);',
        "ethtool-string": 'ethtool_sprintf(&buf, "hello");',
        "ethtool-ok": 'ethtool_sprintf(&buf, "foo: %s", arg);',
        "minmax": "a = min((int)x, y);\nb = max(x, (u32)y);\nc = min((long)x, (int)z);",
        "range": "usleep_range(20, 20);\nusleep_range(100, 50);\nusleep_range(50, 60);",
        "sscanf": 'sscanf(str, "%d", &x);',
        "sscanf-cmp": 'if (sscanf(buf, "%llx", &x) != 1)\n\treturn;',
        "sscanf-assigned": 'rc = sscanf(buf, "%d %d", &x, &y);',
        "extern": "extern int x;\nextern void test(int);\nextern struct foo symbols[];",
        "extern-split": "void func\n(int x);\nint (*call)(int, const char *, enum foo);",
        "braces": "int test(int a,\n\t int b) {\n\treturn a + b;\n}",
        "setup": '__setup("debugval=", set_value);',
        "alloc": "ptr = kmalloc(sizeof(struct node), GFP_KERNEL);",
        "alloc-cast": "item = (struct foo *)kzalloc(sizeof(*item), GFP_KERNEL);",
        "alloc-multiply": "p = kvmalloc(count * sizeof(*p), GFP_KERNEL);",
        "alloc-reverse": "p = kvzalloc(sizeof(*p) * count, GFP_KERNEL);",
        "alloc-constant": "p = kmalloc(sizeof(*p) * MAX_COUNT, GFP_KERNEL);",
        "alloc-multi": "p = kzalloc(sizeof(*p),\n\t    GFP_KERNEL);",
        "alloc-array": "p = kcalloc(sizeof(*p), n, GFP_KERNEL);\np = kmalloc_array(sizeof(int), n, GFP_ATOMIC);",
        "alloc-reuse": "s->ptr = krealloc(s->ptr, size, GFP_ATOMIC);",
        "alloc-ok": "tmp = krealloc(p, size, GFP_KERNEL);\np = kmalloc_obj(*p, GFP_KERNEL);",
    }.items():
        yield case("call-" + name, patch(source))
    yield case("call-header-extern", patch("extern void test(int, void (*)(int), const char *);", "include/test.h"))
    yield case("call-setup-documented", patch('__setup("debugval=", set_value);') + patch("\tdebugval=\tA value", "Documentation/admin-guide/kernel-parameters.txt"))
    yield case("call-linker", patch("#define SYMBOLS _start", "arch/a/vmlinux.lds.h") + patch("extern struct foo _start[];"))
    yield case("call-user", patch("strcpy(a, b);\nstrncpy(a, b, n);\nusleep_range(2, 2);"), "--userspace")


def api():
    for name, source in {
        "semicolon": "do_it();;\nreturn 1; ;  ;",
        "bit": "#define FOO (1ul << 5)\n#define BIG (1ULL << N)\n#define MASK 1 << 4",
        "bit-ok": "#define MASK BIT(2)\n#define ID 3",
        "enabled": "if (IS_ENABLED(FOO))\n\treturn;",
        "enabled-comment": "/* IS_ENABLED(FOO) */",
        "enabled-define": "#if defined(CONFIG_FOO) || defined(CONFIG_FOO_MODULE)\n#endif",
        "fallthrough": "case 1:\n\tdo_it();\n\t/* fall through */\ndefault: ;",
        "fallthru": "/* FALLTHRU */\n/* Intentional fallthrough */\n/* falls through */",
        "default": "case 1:\ncase 3:\ndefault:\n\t;",
        "func": 'pr_info("%s, %s\\n", __FUNCTION__, __FUNCTION__);',
        "time": "f(__DATE__, __TIME__, __TIMESTAMP__);",
        "yield": "yield();\nsema_init(&sem, 0);",
        "bool": "if (flag == true)\n\treturn;\nif (FALSE != foo)\n\treturn;",
        "kstrto": "x = simple_strtoull(buf, NULL, 0);\ny = strict_strtol(buf, 0, &x);",
        "init": "__initcall(do_init);",
        "lock": "if (spin_is_locked(lock))\n\treturn;\nlockdep_set_novalidate_class(lock);",
        "kmap": "p = kmap(page);\nkunmap(page);\np = kmap_atomic(page);\nkunmap_atomic(p);",
        "idr": "DEFINE_IDR(names);\nidr_init(&x);\nidr_init_base(&x, 10);",
        "const": "static struct file_operations foo = {\n\t.owner = THIS_MODULE,\n};",
        "const-ok": "static const struct file_operations foo = { };\nstruct file_operations;",
        "cpus": "if (cpu >= NR_CPUS)\n\treturn;",
        "cpus-ok": "int table[NR_CPUS];\n#define CPU_LIMIT NR_CPUS\n.idx = NR_CPUS,",
        "arch": "#define ARCH_HAS_BAR 1\n#define __ARCH_HAVE_X",
        "likely": "if (likely(code) > 0)\n\treturn;\nif (unlikely(IS_ERR_OR_NULL(p)))\n\treturn;",
        "emit": 'return sysfs_emit(buf, "%d", state);',
        "emit-ok": 'return sysfs_emit(buf, "%d\\n", state);',
        "flex-zero": "struct foo {\n\tu8 items[0];\n};",
        "flex-one": "struct foo {\n\tu8 items[1];\n} __packed;",
        "flex-ok": "struct foo {\n\tint len;\n\tu8 items[];\n};",
        "rcu": "rcu_read_lock_tasks_trace();\nrcu_read_unlock_trace();\nin_atomic();",
    }.items():
        yield case("api-" + name, patch(source))
    yield case("api-prefix", patch("#if defined CFG_FOO || defined CFG_FOO_MODULE\n#endif\nIS_ENABLED(FOO);"), "--fix --kconfig-prefix=CFG_")
    for path in ["drivers/misc", "net", "kernel/rcu", "kernel/bpf", "include/linux/bpf"]:
        yield case("api-atomic-" + path.replace("/", "-"), patch("in_atomic();\ncall_rcu_tasks_trace(cb);", path + "/test.c"))


def permissions():
    for name, text in {
        "debug-world": 'debugfs_create_file("foo", 0666, dir, data, &ops);',
        "debug-decimal": 'debugfs_create_u32("val", 644, dir, &x);',
        "debug-nested": "debugfs_create_bool(name(x, y), 06, dir, &x);",
        "proc-zero": 'proc_create("foo", 0, NULL, &ops);',
        "module": "module_param(val, int, 644);\nmodule_param_named(foo, var, int, 0777);",
        "module-array": "module_param_array_named(foo, var, int, &n, 66);",
        "module-zero": "module_param(val, bool, 0);",
        "sensor": "SENSOR_DEVICE_ATTR(temp, 444, get_temp, NULL, 0);",
        "iio": "IIO_DEV_ATTR_FOO(666, read, write, 0);",
        "rw": "static DEVICE_ATTR(foo, 0644, foo_show, foo_store);",
        "ro": "DEVICE_ATTR(temp, 0444, temp_show, NULL);",
        "wo": "DEVICE_ATTR(set, 0200, NULL, set_store);",
        "rw-symbolic": "DEVICE_ATTR(value, S_IRUGO | S_IWUSR, value_show, value_store);",
        "rw-paren": "DEVICE_ATTR(value, (0644), value_show, value_store);",
        "functions": "DEVICE_ATTR(temp, 0644, read_temp, write_temp);",
        "weird": "DEVICE_ATTR(test, 0600, do_show, NULL);",
        "world": "DEVICE_ATTR(test, 0666, show, store);",
        "symbolic": "int x = S_IRUSR | S_IWGRP | S_IROTH;\nint y = S_IRWXUGO;",
        "symbolic-world": 'debugfs_create_u64("foo", S_IRUGO | S_IWOTH, dir, &var);',
        "license-bad": 'MODULE_LICENSE("MIT");',
        "license": 'MODULE_LICENSE("GPL v2");',
        "license-ok": 'MODULE_LICENSE("Dual BSD/GPL");\nMODULE_LICENSE("GPL");',
        "sysctl": ".extra1 = &zero,\n.extra2 = &int_max,",
        "table": "static const struct pci_device_id ids[] = {\n\t{ 1, 2 },\n};",
        "table-ok": "static const struct pci_device_id ids[] = {\n\t{ 1, 2 },\n\t{ 0, },\n};",
        "table-null": "static const struct usb_device_id ids[] = {\n\t{ .name = NULL },\n};",
        "free": "struct foo *p __free(kfree);\nint *a __free(kfree), *b __free(kfree);",
        "free-ok": "struct foo *p __free(kfree) = NULL;",
    }.items():
        yield case("perms-" + name, patch(text))

def regressions():
    yield case("regression-semicolon-spacing", patch("return 1; ;  ;"), "--types=SPACING --fix")
    yield case("regression-truncated-hunk", b"@@ -1,2 +1,3 @@")
    yield case("regression-early-showfile", CLEAN.replace(b"\n", b"\r\n"), "--showfile")
    yield case("regression-control-del", patch("/* \x7f */  "))
    for name, bad in [("surrogate", b"\xed\xa0\x80"), ("unicode-range", b"\xf4\x90\x80\x80"),
                      ("surrogate-prefix", b"ab\xed\xbf\xbf")]:
        yield case("regression-" + name, patch("/* bad */").replace(b"bad", bad))

    for name, text in {
        "address-member": "take_lock(&(obj->lock));",
        "address-double": "return link(&(p->x.key), &(q->x.key),\n\t    name);",
        "pointer-return": "unsigned (*func)(struct file *);",
        "prototype-repeat": "extern int alloc_region(dev_t *, unsigned, unsigned, const char *);",
        "decl-attribute": "volatile unsigned long sample __sample;\nEXPORT_SYMBOL(sample);",
        "camel-case": "case Root_NFS:\n\tbreak;\nreturn Root_NFS;",
        "camel-return": "case Root_USB: return Root_EFI;\nreturn Root_USB;",
    }.items():
        yield case("regression-" + name, patch(text, "include/linux/fs.h" if name == "prototype-repeat" else "kernel/sample.c"))

def declarations():
    for name, source in {
        "blank": "\tint count;\n\tfoo(count);",
        "guard": "\tint count;\n\n\tfoo(count);",
        "label": "\tbad_label:\n\treturn -EINVAL;",
        "switch": "\tswitch (val) {\n\t\tcase 1:\n\t\t\tbreak;\n\t\tdefault:\n\t\t\treturn;\n\t}",
        "deep": "\t"*6 + "if (x)\n" + "\t"*7 + "ok();",
        "conditional": "\tif (x)\n\tfoo();",
        "extra-conditional": "\tif (x)\n\t\t\tfoo();",
        "trailing-semi": "\tif (x);\n\t\tfoo();",
        "open": "\tret = action(\n\t\targ);",
        "else": "\tif (a)\n\t\treturn;\n\telse\n\t\tdo_it();",
        "break": "\t\treturn -EIO;\n\t\tbreak;",
        "cvs": "/* $Id: tmp $ */\n/* $Revision$ */",
        "hotplug": "static int __devinit probe(struct device *dev);\nint __devexitdata mark;",
        "self": "int x = x;\nfoo = *(&foo);",
        "self-ok": "int x = y;\nx = x + 1;",
        "deref": "\tret = ptr->\n\t\tfield;",
        "bare": "static unsigned value;\nsigned *p;\nunsigned long count;",
        "initializer": "int foobar = 0;\nstatic int enabled = 0;\nbool flag = false;\nint *ptr = NULL;",
        "order": "char unsigned index;\nshort unsigned int code;\nlong signed value;\nlong long int large;",
        "const": "const int const *ptr;\nconst char const name;\nconst static int a;\nstatic int const b;",
        "const-ok": "const int * const ptr;\nstatic const unsigned int c;",
        "names": 'static const char *names[] = { "abc" };\nconst char name[] = "hello";\nstatic char foo[] = "name";',
        "local": '\tchar *strs[] = { "text", "next" };',
        "array": "\tn = sizeof(nums) / sizeof(nums[0]);",
        "empty": "static int do_test()\n{\n\treturn 0;\n}",
        "typedef": "typedef unsigned int local_t;\ntypedef void (*callback)(int);",
        "pointers": "char* name;\nunsigned long * * ptr;\nchar * const * val;\np = (char*)value;",
        "warning": "BUG();\nBUG_ON(bad);\nBUILD_BUG_ON(bad);",
        "version": "#if LINUX_VERSION_CODE > KERNEL_VERSION(5, 1, 0)\n#endif",
        "print": 'if (printk_ratelimit())\n\tdev_printk(KERN_DEBUG, dev, "warn\\n");\ntrace_printk("x");',
        "errno": "\treturn -ENOSYS;\n\treturn -ENOTSUPP;\n\treturn ENOMEM;",
        "brace": "int foo(void) {\n\treturn 0;\n}",
        "brace-next": "struct foo\n{\n\tint a;\n};",
        "brace-assign": "int foo[] =\n{\n\t2, 3,\n};",
        "brace-if": "\tif (a)\n\t{\n\t\tbar();\n\t}",
        "brace-missing": "struct foo{\n\tint a;\n};",
        "funcptr": "int( * fn ) (int arg);",
        "funcptr-ok": "int (*fn)(int arg);",
        "export": "int bar;\nEXPORT_SYMBOL(foo);",
        "export-ok": "int bar;\nEXPORT_SYMBOL_GPL(bar);",
        "literal-storage": "const $Storage static int x;",
        "disabled-multiple": "int a, b, c;",
        "volatile": "volatile int field;\nasm volatile (\"nop\");",
        "fallback": "my_type x;\nuncertain_type a, b;\nint (*func)(foo_t arg);",
    }.items():
        yield case("decl-" + name, patch(source))
    for level in (1, 2):
        for key, text in (("type", "int\nstruct foo *\nint a;\nchar *s;"), ("attr", "const\nvolatile\nstatic const char *ptr;")):
            yield case(f"decl-debug-{key}-{level}", patch(text), f"--debug {key}={level}")


def controls():
    for name, text in {
        "semicolon": "f();g();",
        "inc": "x ++ y;\ni++j;\n-- x;",
        "end-op": "ret = a+\n\tb;",
        "case-space": "case 1 :\n\tbreak;\nname :",
        "close": "\t}else {",
        "fn-pointer": "(ptr->do_it)(arg);",
        "parens": "\tif ((x == y))\n\t\treturn;",
        "parens2": "\tif ((p->value) && (x > 1))\n\t\tact();",
        "comma": "\tfoo(a), bar(b);",
        "ret-call": "\treturn (val);",
        "ret-op": "\treturn(foo) + bar;",
        "ret-void": "void foo(void)\n{\n\tdo_it();\n\treturn;\n}",
        "assign": "\tif ((ret = get_value(dev)))\n\t\treturn ret;",
        "assign-compare": "\tif (!(v = f()) == 1) {\n\t\treturn 2;\n\t}",
        "assign-acquire": "\tif ((ret = ACQUIRE_ERR(name, &lock)))\n\t\treturn ret;",
        "assign-mixed": "\tif ((a = fn()) || (b = ACQUIRE_ERR(f, &x)))\n\t\treturn;",
        "hex-boolean": "\tif (x && 0x10)\n\t\treturn;",
        "trail-else": "\telse foo();",
        "trail-if": "\t} if (cond) {",
        "trail-case": "\tcase FOO: do_it();",
        "else-after": "\tif (ok) {\n\t\tgood();\n\t}\n\telse {\n\t\tbad();\n\t}",
        "while-after": "\tdo {\n\t\tact();\n\t}\n\twhile (run);",
        "arms": "\tif (ok) {\n\t\tgood();\n\t} else {\n\t\tbad();\n\t}",
        "mixed": "\tif (ok) {\n\t\tgood();\n\t\tfinish();\n\t} else\n\t\tbad();",
        "single-while": "\twhile (pending) {\n\t\tprocess();\n\t}",
        "blank": "\tif (x) {\n\n\t\tfoo();\n\n\t}",
        "embedded": 'void some_func(void)\n{\n\tpr_info("some_func: hi\\n");\n}',
        "trace": '\tpr_info("enter %s\\n", __func__);',
        "space": '\tpr_warn("message  \\n");',
        "concat": '\tpr_warn("hello"MSG"world");',
        "fragments": '\tputs("hello" " " "again");',
        "continuation": '\tputs("long \\\nstring");',
        "if-constant": "#if 0\ncode();\n#endif\n#if 1\nrun();\n#endif",
        "skip-staging": "\tif ((a == b) || (x == y))\n\t\tgo();",
        "negative": "\tif (x && y)\n\t\tgo();\n\treturn -EINVAL;",
    }.items():
        yield case("control-" + name, patch(text, "drivers/staging/a.c" if name == "skip-staging" else "kernel/sample.c"))

def metadata():
    start = b"From: Dev Tester <dev@example.com>\nSubject: [PATCH] test: Update sample\n\nUpdate the sample.\n\n"
    for name, tag in {
        "leading": " Signed-off-by: Dev Tester <dev@example.com>",
        "quote": "Signed-off-by: Tester, Dev <dev@example.com>",
        "unbracketed": "Signed-off-by: Dev Tester dev@example.com",
        "punctuation": "Signed-off-by: Dev Tester <dev@example.com,>",
        "address-comment": "Signed-off-by: Dev Tester <dev(me)@example.com>",
        "two-comments": "Signed-off-by: Dev Tester (A) (B) <dev@example.com>",
        "suffix": "Signed-off-by: Dev Tester <dev@example.com> [v2]",
        "trailer": "Signed-off-by: Dev Tester <dev@example.com> /* ok */",
        "report-end": "Reported-by: Test User <user@example.com>",
        "coauthor-end": "Co-developed-by: Test User <user@example.com>",
    }.items():
        data = start + tag.encode() + b"\n"
        if not name.endswith("-end"):
            data += b"---\n" + CLEAN
        yield case("meta-" + name, data)
    yield case("meta-charset", b'Content-Type: text/plain; charset="iso-8859-1"\n' + start + "Update café.\n---\n".encode() + CLEAN)
    yield case("meta-word-multi", patch("/* This is the\n * the issue.\n */"))
    yield case("meta-long-string", patch('value = "' + "a" * 120 + '",'))
    for name, path, source in [
        ("comment", "test.c", "/* " + "x" * 120 + " */"),
        ("string", "test.c", 'value = "' + "x" * 120 + '",'),
        ("fallthrough", "test.c", "\t/* fall through */"),
        ("fsf", "test.c", "/* Write to the Free Software Foundation */"),
        ("spdx", "Documentation/devicetree/bindings/test.yaml", "# SPDX-License-Identifier: MIT"),
        ("typo", "test.c", "/* teh adress of the device */"),
        ("bug", "test.c", "BUG();"),
        ("license", "test.c", 'MODULE_LICENSE("GPL v2");'),
        ("no-newline", "test.c", "int i;  "),
        ("file-name", "with spaces.c", "int i;  "),
    ]:
        data = source.encode() + (b"" if name == "no-newline" else b"\n")
        yield ("meta-file-" + name, [*SHOW.split(), "-f", "--strict", "--fix", path], b"", {path: data}, False, {})


def tree():
    base = {name: b"" for name in ("COPYING", "CREDITS", "Kbuild", "MAINTAINERS", "Makefile", "README")}
    for folder in "arch include drivers fs init ipc kernel lib scripts Documentation".split():
        base[folder + "/.keep"] = b""
    asm = {"include/linux/example.h": b"#include <asm/example.h>\n",
           "include/linux/time.h": b"#include <asm/time.h>\n"}
    spdx = {"scripts/spdxcheck.py": (b"#!/usr/bin/env python3\nimport sys\nif 'UNKNOWN' in sys.stdin.read(): print('invalid')\n", 0o755)}
    moved = {"scripts/get_maintainer.pl": b'print "Obsolete\\n" if $ARGV[-1] eq "drivers/sample.c";\n'}
    dt = {"Documentation/devicetree/bindings/vendor-prefixes.yaml": b'  "^demo,.*":\n',
          "Documentation/devicetree/bindings/example.yaml": b"compatible: demo,example\n"}
    header = {"include/linux/example.h": b"#define ExistingName 10\nstruct ExistingStruct;\n"}
    def scenario(name, data, files=None, *, git=False, flags="", env=None, **opts):
        return ("tree-" + name, ["--strict", "--show-types", *flags.split(), "-"], data,
                {**base, **(files or {})}, git, env or {}, opts)
    yield scenario("normal", CLEAN)
    yield scenario("prefix", CLEAN.replace(b"+++ b/kernel/", b"+++ kernel/"))
    yield scenario("obsolete", patch("int foo;", "drivers/sample.c"), moved)
    yield scenario("maintained", patch("int val;"), moved)
    yield scenario("relative", b"Subject: [PATCH] test: Change header\n\nRemove /build/linux/include/linux/example.h in this change.\n---\n" + CLEAN, asm)
    for path in ("arch/x86", "drivers", "include/linux"):
        yield scenario("asm-" + path.replace("/", "-"), patch("#include <asm/example.h>\n#include <asm/time.h>", path + "/example.h"), asm)
    yield scenario("spdx", patch("// SPDX-License-Identifier: UNKNOWN", start=1), spdx, git=True)
    yield scenario("spdx-valid", patch("// SPDX-License-Identifier: GPL-2.0-only", start=1), spdx, git=True)
    yield scenario("spdx-no-git", patch("// SPDX-License-Identifier: UNKNOWN", start=1), spdx)
    yield scenario("spdx-no-exec", patch("// SPDX-License-Identifier: UNKNOWN", start=1), {"scripts/spdxcheck.py": b""}, git=True)
    yield scenario("compat", patch('compatible = "other,test", "demo,example", "pci123,device";', "arch/sample.dts"), dt)
    yield scenario("compat-c", patch('.compatible = "demo,missing",'), dt)
    yield scenario("compat-absent", patch('compatible = "demo,unknown";', "test.dts"))
    yield scenario("cache-cold", patch("int ExistingName;\nint NewSymbol;\nstruct ExistingStruct x;"), header)
    yield scenario("cache-warm", patch("int CachedName;\nint OtherName;"), {**header, ".checkpatch-camelcase.date.202401010000": b"CachedName\n"})
    yield scenario("cache-old", patch("int OtherName;"), {**header, ".checkpatch-camelcase.date.202301010000": b"OldName\n"})
    yield scenario("cache-git", patch("int ExistingName;\nint OtherName;"), header, git=True, tracked=list(header))
    yield scenario("cache-source", patch("int ThisValue;\nint ThatValue;"), {"kernel/sample.c": b"int ThisValue;\n"})
    yield scenario("cache-empty", patch("int SomeValue;"))
    stamp = ".checkpatch-camelcase.date.202401010000"
    yield scenario("cache-dir", patch("int CamelOne;"), {**header, stamp: (None, 0o755)})
    yield scenario("cache-unreadable", patch("int CamelOne;"), {**header, stamp: (b"CamelOne\n", 0o000)})
    yield scenario("cache-others", patch("int CamelOne;"),
                   {**header, ".checkpatch-camelcase.notes": b"user file\n",
                    ".checkpatch-camelcase.git.zz": b"OldName\n", ".checkpatch-camelcase-other": b"kept\n"})
    yield scenario("cache-git-others", patch("int CamelOne;"),
                   {**header, ".checkpatch-camelcase.notes": b"user file\n"}, git=True, tracked=list(header))
    yield scenario("explicit-root", CLEAN, flags="--root=.")
    # An unset PATH makes upstream's which() warn on each call and fail.
    unset = {"PATH": None}
    fixes = (b"Subject: [PATCH] demo: Fix value\n\nFixes: 1234567890ab (\"demo: Old\")\n"
             b"Signed-off-by: J Doe <j@example.org>\n---\n" + CLEAN)
    yield scenario("path-unset-spdx", patch("// SPDX-License-Identifier: UNKNOWN", start=1), spdx, git=True, env=unset)
    yield scenario("path-unset-fixes", fixes, git=True, env=unset)
    yield scenario("path-unset-no-git", fixes, env=unset)
    yield ("tree-nested-root", ["--root=linux", "--show-types", "-"], CLEAN,
           {"linux/" + p: data for p, data in base.items()}, False, {})

def interface():
    import json
    from pathlib import Path

    options = json.loads(Path(__file__).with_name("inventory.json").read_text())["options"]
    for opt in options:
        for alias in opt.rstrip("!+").split("|"):
            if "=" in alias:
                continue
            for neg in ("", "no-", "no") if opt.endswith("!") else ("",):
                name = f"interface-{neg}{alias}"
                flag = "--" + neg + alias
                git = not neg and alias in ("g", "git")
                argv = [*SHOW.split(), flag, "HEAD" if git else "demo.c" if not neg and alias in ("f", "file") else "demo.patch"]
                yield (name, argv, b"", {}, git, {})
    for name, flags, env in [
        ("tty-default", [], {}),
        ("tty-always", ["--color=always"], {}),
        ("tty-no-color", [], {"NO_COLOR": "1"}),
        ("tty-never", ["--color=never"], {}),
        ("tty-disabled", [], {"ANSI_COLORS_DISABLED": "1"}),
        ("tty-catalog", ["--list-types"], {}),
        ("tty-help", ["--version"], {}),
        ("tty-terse", ["--terse"], {}),
        ("pipe-provided", ["--color=always"], {"NO_COLOR": "1"}),
        ("pipe-ansi", ["--color=always"], {"ANSI_COLORS_DISABLED": "1"}),
        ("renamed-help", ["--help"], {}),
        ("renamed-error", ["--bad-option"], {}),
        ("renamed-flag", ["--invalid"], {}),
        ("renamed-report", ["--summary-file"], {}),
        ("renamed-list", ["--list-types", "--verbose"], {}),
    ]:
        program = "scripts/checkpatch-rs" if name.startswith("renamed-") else "scripts/checkpatch.pl"
        yield (name, [*SHOW.split(), *flags, "demo.patch"], b"", {}, False, env,
               {"tty": name.startswith("tty-"), "program": program})
    for name, args in {
        "short": "-q -v --no-tree",
        "posix": "--no-tree demo.patch -q",
        "key-invalid": "--no-tree --min-conf-desc-length=-1 --max-line-length=-1",
        "int-underscore": "--no-tree --tab-size=1_6",
        "invalid-int-format": "--no-tree --tab-size=_8",
        "invalid-int-empty": "--no-tree --tab-size=",
        "empty-color": "--no-tree --color=",
        "spaced-color": "--no-tree --color never",
        "double-color": "--no-tree --color=always --no-color",
        "reverse-color": "--no-tree --nocolor --color=always",
        "ignore": "--no-tree --ignore=SPACING --ignore=TYPOS --ignore=split_string",
        "test": "--no-tree --fix --test-only=kfree(NULL)",
        "case-color": "--no-tree --Color",
        "bad-capital": "--no-tree --BoGuS=1 --TAB-SIZE=x --SHOW-TYPES=1 --IGNORE=",
        "unknown": "--no-tree --strictly -bad --invalid-option -VV",
        "bad-debug": "--no-tree --debug=test=1",
        "no-arg": "--no-tree --no-color=never",
        "debug-repeat": "--no-tree --debug=values=0 --debug=values=2",
        "no-debug": "--no-tree --debug=type=0",
        "debug-possible": "--no-tree --debug=possible=1",
        "summary-repeat": "--no-tree --summary-file --no-summary --summary",
        "named-fix": "--no-tree --fix --no-fix-inplace --no-fix",
        "empty-filter": "--no-tree --types=, --ignore=,",
        "comma-filter": "--no-tree --types=split_string,#name,needless_if",
    }.items():
        yield ("flags-" + name, args.split() + ["demo.patch"], b"", {}, False,
               {"POSIXLY_CORRECT": "1"} if name == "posix" else {})
    for name, data in {
        "script": {".scripts/.checkpatch.conf": b"-q --show-types # test\n--types NEEDLESS_IF\n"},
        "cwd": {".checkpatch.conf": b" -q   --show-types \n", "home/.checkpatch.conf": b"--verbose\n"},
        "override": {".checkpatch.conf": b"--tree --no-show-types\n"},
        "invalid": {".checkpatch.conf": b"--fake=arg\n"},
        "filters": {".checkpatch.conf": b"--types SPLIT_STRING\n--types NEEDLESS_IF\n--ignore SPLIT_STRING\n"},
    }.items():
        yield ("flags-config-" + name, [*SHOW.split(), "demo.patch"], b"", data, False, {})
    home = {"home/.checkpatch.conf": b"--types NEEDLESS_IF\n"}
    for name, value in [("unset", None), ("empty", ""), ("list", "absent:home"),
                        ("leading", ":absent"), ("trailing", "home:")]:
        yield ("env-home-" + name, [*SHOW.split(), "demo.patch"], b"", home, False, {"HOME": value})
    for name, args, git in [
        ("help", ["--help"], False),
        ("codespell", ["--no-tree", "--codespell", "demo.patch"], False),
        ("inputs", ["--no-tree", "demo.patch", "clean.patch"], False),
        ("file", ["--no-tree", "-f", "demo.c"], False),
        ("git", ["--no-tree", "--git", "HEAD~1..HEAD"], True),
        ("tracked", ["--no-tree", "tracked.c"], True),
    ]:
        yield ("env-path-unset-" + name, [*SHOW.split(), *args], b"", {}, git, {"PATH": None})
    yield ("env-home-unset-config-dir", [*SHOW.split(), "demo.patch"], b"", home, False,
           {"HOME": None, "CHECKPATCH_CONFIG_DIR": "absent"})
    for name, extra, options in [
        ("missing-spelling", {"scripts/spelling.txt": None}, []),
        ("missing-const", {"scripts/const_structs.checkpatch": None}, []),
        ("missing-doc", {"Documentation/dev-tools/checkpatch.rst": None}, ["--verbose"]),
        ("invalid-const", {"scripts/const_structs.checkpatch": b"bad name\nsample\n"}, []),
        ("missing-typedefs", {}, ["--typedefsfile=none.txt"]),
        ("invalid-typedefs", {"defs.txt": b"# extra\nfoo bar\nmy_foo\n"}, ["--typedefsfile=defs.txt"]),
        ("user-dict", {"dict.txt": b"wurd->word\nwrod->word, disabled\n"}, ["--codespell", "--codespellfile=dict.txt"]),
        ("custom-spelling", {"scripts/spelling.txt": b"wurd||word\n"}, []),
        ("missing-dict", {}, ["--codespell", "--codespellfile=none.txt"]),
        ("false-dict", {}, ["--codespell", "--codespellfile=0"]),
        ("empty-dict", {}, ["--codespell", "--codespellfile="]),
        ("reset-dict", {"dict.txt": b"wurd->word\n"}, ["--codespell", "--codespellfile=dict.txt", "--codespellfile=0"]),
        ("filtered-const", {"scripts/const_structs.checkpatch": None}, ["--ignore=CONST_STRUCT"]),
    ]:
        yield ("resources-" + name, [*SHOW.split(), "--fix", *options, "-"], patch("struct sample ops;\n/* wurd and wrod */"), extra, False, {}, {"absolute": True})
    for name, args, data in [
        ("alt-git", ["--git", "HEAD"], {}),
        ("git-mixed", ["tracked.c", "clean.patch", "bad.patch"], {}),
        ("git-log", ["--git", "HEAD~2..HEAD", "HEAD~1"], {}),
        ("git-miss", ["--git", "000000000000"], {}),
        ("git-count0", ["--git", "HEAD-0"], {}),
        ("git-empty", ["--git", "HEAD..HEAD", "HEAD"], {}),
        ("git-repeat", ["--git", "HEAD", "HEAD"], {}),
        ("git-optfix", ["--git", "--fix", "HEAD"], {}),
        ("git-inplace", ["--git", "--fix-inplace", "HEAD"], {}),
        ("git-range-reverse", ["--git", "HEAD..HEAD~1"], {}),
        ("git-two-dot", ["-g", "HEAD~1.."], {}),
        ("git-three-dot", ["-g", "HEAD~2...HEAD"], {}),
        ("stdin-and-file", ["-", "bad.patch"], {}),
        ("tracked-path", ["./tracked.c"], {}),
        ("tracked-then-file", ["tracked.c", "demo.patch"], {}),
        ("sidecar-failure", ["--fix", "bad.patch"], {"bad.patch.EXPERIMENTAL-checkpatch-fixes": (None, 0o755)}),
        ("inplace-mode", ["--fix-inplace", "mode.patch"], {"mode.patch": (HIDDEN, 0o751)}),
        ("sidecar-existing", ["--fix", "demo.patch"], {"demo.patch.EXPERIMENTAL-checkpatch-fixes": (b"previous", 0o600)}),
    ]:
        git = name.startswith(("git-", "tracked", "alt-git"))
        yield ("io-" + name, [*SHOW.split(), *args], HIDDEN, data, git, {"GIT_DIR": "repo.git", "GIT_WORK_TREE": "."} if name == "alt-git" else {})
    # Upstream matches a tracked name as a regular expression.
    for name, path in [("plus", "x+y.c"), ("class", "x[1].c"), ("dot", "x.y.c"), ("star", "xy*.c")]:
        yield ("io-tracked-regex-" + name, [*SHOW.split(), path], b"", {path: b"int x;  \n"}, True, {},
               {"tracked": [path]})
