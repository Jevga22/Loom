import json
import sys

programs = set()
for line in sys.stdin.buffer:
    try:
        event = json.loads(line)
    except ValueError:
        sys.stderr.buffer.write(line)
        continue
    if isinstance(event, dict) and event.get("reason") == "compiler-artifact" and event["target"]["name"] == "LoomDesktop":
        programs.add(event["executable"])
if len(programs) != 1:
    sys.exit(f"expected Cargo to report one program; found {len(programs)}")
sys.stdout.buffer.write(programs.pop().replace("\\", "/").encode("utf-8"))
