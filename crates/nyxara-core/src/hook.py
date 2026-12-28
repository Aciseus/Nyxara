"""Works for Nyxara with a plugin that is a Python file: python -c <this> <file> <task>

describe  Says as JSON what the plugin is for. The file is only read for this, nothing in it runs.
convert   Turns the game's file on the input into the plugin's own kind and writes that to the output.
back      The other way round. The game's file as it was is the one named in NYXARA_ORIGINAL.

Whatever else the plugin prints goes to the error output, so that it cannot get into the result.
"""
import sys

here = sys.path[:1] if sys.path[:1] == [""] else []
del sys.path[:len(here)]  # so that a plugin called json.py does not get into the way of these
import ast
import importlib.util
import json
import os

sys.path[:0] = here


def describe(source):
    """What the file's plain assignments and functions say, or {} if it is not a plugin."""
    said, functions = {}, set()
    for part in ast.parse(source).body:
        if isinstance(part, ast.FunctionDef):
            functions.add(part.name)
            continue
        targets = getattr(part, "targets", None) or [getattr(part, "target", None)]
        for name in (target.id for target in targets if isinstance(target, ast.Name)):
            said.pop(name, None)
            try:
                said[name] = ast.literal_eval(part.value)
            except (AttributeError, TypeError, ValueError):
                pass  # worked out when it runs, so not known
    start = said.get("MAGIC", b"")
    start = start.encode() if isinstance(start, str) else bytes(start)
    if "convert" not in functions or not (said.get("MATCH") or start):
        return {}
    return {"match": said.get("MATCH", ""), "ext": said.get("EXT", ""), "magic": start.hex(), "back": "back" in functions}


def work(file, task):
    if task == "describe":
        with open(file, "rb") as source:
            return json.dumps(describe(source.read())).encode()
    spec = importlib.util.spec_from_file_location("nyxara_plugin", file)
    plugin = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(plugin)
    given = [os.environ.get("NYXARA_ENTRY", "")]
    if task == "back":
        with open(os.environ["NYXARA_ORIGINAL"], "rb") as original:
            given.append(original.read())
    made = getattr(plugin, task)(*given, sys.stdin.buffer.read())
    if not isinstance(made, (bytes, bytearray)):
        raise TypeError(f"{task} has to return bytes, not {type(made).__name__}")
    return made


result = os.dup(1)
os.dup2(2, 1)
sys.stdout = sys.stderr
try:
    made = work(*sys.argv[1:3])
except BaseException as error:
    sys.exit(f"{type(error).__name__}: {error}")
with os.fdopen(result, "wb") as output:
    output.write(made)
