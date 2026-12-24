"""Drive `clonebio mcp` with the official `mcp` Python SDK (stdio client).
usage: mcp_check.py <clonebio-binary> <root-folder>"""
import asyncio, json, sys, os
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client
import mcp
B, ROOT = sys.argv[1], sys.argv[2]
import random
_r = random.Random(3)
TEMPLATE = "".join(_r.choice("ACGT") for _ in range(500))
async def session(extra):
    return stdio_client(StdioServerParameters(command=B, args=["mcp", "--root", ROOT, *extra]))
async def main():
    print("mcp python SDK", getattr(mcp, "__version__", "?") or "")
    async with stdio_client(StdioServerParameters(command=B, args=["mcp", "--root", ROOT])) as (r, w):
        async with ClientSession(r, w) as s:
            init = await s.initialize()
            print("initialize ->", init.protocol_version, init.server_info.name, init.server_info.version)
            tools = (await s.list_tools()).tools
            names = [t.name for t in tools]
            print("tools/list ->", len(names), "tools; first:", names[:5])
            bad = [t.name for t in tools if not t.input_schema or t.input_schema.get("type") != "object"]
            print("tools without an object.input_schema:", bad)
            async def call(name, args):
                res = await s.call_tool(name, args)
                txt = res.content[0].text if res.content else ""
                return res.is_error, txt, res.structured_content
            def cli(*a): return json.loads(__import__("subprocess").run([B, *a], capture_output=True, text=True).stdout)["result"]
            def js(txt): return json.loads(txt)
            results = []
            def rec(name, ok, note): results.append((name, ok, note)); print(f"  [{'PASS' if ok else 'FAIL'}] {name}: {note}")
            # 1 qpcr
            err, txt, sc = await call("qpcr_design", {"sequence": TEMPLATE, "chemistry": "sybr", "max_results": 2})
            d = js(txt); c = cli("qpcr", TEMPLATE, "--chemistry", "sybr", "--max-results", "2")
            rec("qpcr_design", not err and d["assays"][0]["forward"]["seq"] == c["assays"][0]["forward"]["seq"], f"first assay {d['assays'][0]['forward']['seq']} (same as CLI)")
            # 2 lamp
            err, txt, sc = await call("lamp_design", {"sequence": TEMPLATE, "max_results": 1})
            d = js(txt); c = cli("lamp", TEMPLATE, "--max-results", "1")
            rec("lamp_design", not err and d["sets"][0]["fip"] == c["sets"][0]["fip"], f"FIP {d['sets'][0]['fip'][:30]}... (same as CLI)")
            # 3 fold
            err, txt, sc = await call("fold_rna", {"sequence": "GGGCGAAAGCCC"})
            rec("fold_rna", not err and js(txt)["dotBracket"] == "((((....))))", js(txt)["dotBracket"])
            # 4 cas13
            err, txt, sc = await call("cas13_design", {"sequence": TEMPLATE[:200], "enzyme": "rfxcas13d", "top": 2})
            d = js(txt); c = cli("crispr-cas13", TEMPLATE[:200], "--enzyme", "rfxcas13d", "--top", "2")
            rec("cas13_design", not err and d["guides"][0]["spacer"] == c["guides"][0]["spacer"], f"spacer {d['guides'][0]['spacer'][:20]}... (same as CLI)")
            # 5 prime
            alt = "A" if TEMPLATE[250] != "A" else "C"
            err, txt, sc = await call("prime_edit_design", {"sequence": TEMPLATE, "edit_start": 251, "ref_len": 1, "new_seq": alt})
            d = js(txt) if not err else {}
            c = cli("crispr-prime", TEMPLATE, "--pos", "251", "--ref-len", "1", "--new", alt)
            rec("prime_edit_design", not err and d["designs"][0]["spacer"] == c["designs"][0]["spacer"], f"{len(d['designs'])} designs; edit_start is 1-based like the CLI --pos")
            # write tool refused without --allow-write
            target = os.path.join(ROOT, "should_not_exist.gb")
            err, txt, sc = await call("write_sequence_file", {"sequence": "ACGTACGTACGT", "output_path": target})
            rec("write_sequence_file refused without --allow-write", err and not os.path.exists(target), txt[:110])
            # outside the root
            err2, txt2, _ = await call("sequence_info", {"file": "/etc/hosts"})
            rec("file outside --root refused", err2, txt2[:100])
            tr = next(t for t in tools if t.name == "write_sequence_file")
            print("  annotations", tr.annotations)
            # unknown tool and bad args
            try:
                err, txt, _ = await call("no_such_tool", {})
                print("unknown tool: isError", err, txt[:100])
            except Exception as e: print("unknown tool raised:", type(e).__name__, str(e)[:100])
asyncio.run(main())

async def writable():
    print("--- second server: --allow-write")
    async with stdio_client(StdioServerParameters(command=B, args=["mcp", "--root", ROOT, "--allow-write"])) as (r, w):
        async with ClientSession(r, w) as s:
            await s.initialize()
            t = os.path.join(ROOT, "written_by_mcp.gb")
            if os.path.exists(t): os.remove(t)
            a = await s.call_tool("write_sequence_file", {"sequence": "ACGTACGTACGTAAGCTT", "output_path": t})
            print("  write with --allow-write: is_error", a.is_error, "file exists:", os.path.exists(t))
            b = await s.call_tool("write_sequence_file", {"sequence": "ACGTACGTACGTAAGCTT", "output_path": t})
            print("  second write to same path (must not replace): is_error", b.is_error, b.content[0].text[:100])
            c = await s.call_tool("write_sequence_file", {"sequence": "ACGT", "output_path": "/private/tmp/outside_root_clonebio_test.gb"})
            print("  write outside root: is_error", c.is_error, c.content[0].text[:100], "created:", os.path.exists("/private/tmp/outside_root_clonebio_test.gb"))
            os.remove(t)
asyncio.run(writable())
