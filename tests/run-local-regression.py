
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[1]

tests = ['tests/authorization/auth-vector.mjs', 'tests/battle/loadout.mjs', 'tests/battle/projectile-feedback.mjs', 'tests/client/spell-copy-exploding-sand-layout.mjs', 'tests/client/companion-render.mjs', 'tests/client/random-lightning-visual.mjs', 'tests/client/exploding-sand-visual.mjs', 'tests/client/card-dictionary.mjs', 'tests/client/levels.mjs', 'tests/client/metadata.mjs', 'tests/client/diagnostics.mjs', 'tests/client/deck-sort.mjs', 'tests/client/preview.mjs', 'tests/client/visual-feedback.mjs', 'tests/client/self-target.mjs', 'tests/client/projection-calibration.mjs', 'tests/client/card-notices.mjs', 'tests/client/killing-melon-visual.mjs', 'tests/client/control-immune-carrot-visual.mjs', 'tests/client/crystal-ball-visual.mjs', 'tests/client/teleporter-visual.mjs', 'tests/client/card-order-strengthener-visual.mjs', 'tests/client/protective-bird-visual.mjs', 'tests/client/animal-eater-visual.mjs', 'tests/client/slingshot-visual.mjs', 'tests/client/merging-fire-render.mjs', 'tests/client/hatching-dragon-egg-render.mjs', 'tests/client/attack-adding-cone-render.mjs', 'tests/client/move-source.mjs', 'tests/client/invincible-mover-render.mjs', 'tests/client/water-gun-render.mjs', 'tests/client/projection.mjs', 'tests/client/render.mjs', 'tests/client/snapshot.mjs', 'tests/client/summon-placement-wire.mjs', 'tests/network/rate-options.mjs', 'tests/network/transport.mjs']
baseline = {'tests/network/rate-options.mjs'}

commands = [
    ("Rust", ["cargo", "test", "--locked",
              "--no-fail-fast"], root / "server"),
    ("Client build", ["npm", "run", "build"],
     root / "client"),
]

for path in tests:
    commands.append((
        path,
        ["node", "--experimental-strip-types", path],
        root
    ))

commands.append(("projection default parity",
                 ["node", "tests/client/projection-config-parity.mjs"], root))

failed = []
known_failed = []

for name, args, cwd in commands:
    print("\nRUN:", name, flush=True)
    try:
        result = subprocess.run(args, cwd=cwd, timeout=1800)
        code = result.returncode
    except (OSError, subprocess.TimeoutExpired):
        code = 1

    if code:
        if name in baseline:
            known_failed.append(name)
        else:
            failed.append(name)

print("Unexpected failures:", failed)
print("Known baseline failures:", known_failed)

sys.exit(1 if failed else 0)
