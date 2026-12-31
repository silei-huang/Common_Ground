"""Central test definitions; unclassified files are reported by inventory, not run."""
from dataclasses import dataclass, replace
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

@dataclass(frozen=True)
class Test:
    id: str
    command: tuple[str, ...]
    groups: tuple[str, ...]
    platforms: tuple[str, ...] = ('darwin', 'linux', 'win32')
    requires: tuple[str, ...] = ()
    depends: tuple[str, ...] = ()
    timeout: int = 180
    administrator: bool = False
    cleanup: str = 'isolated temporary user home; test owns subprocess cleanup'
    covers: tuple[str, ...] = ()
    blocked_exit_codes: tuple[int, ...] = ()
    environment: tuple[tuple[str, str], ...] = ()
    parallel_safe: bool = False
    leased_port: bool = False


PARALLEL_READ_ONLY = frozenset({
    'tests/client/battle-session.mjs',
    'tests/client/default-config.mjs',
    'tests/client/default-deck.mjs',
    'tests/client/summon-placement.mjs',
    'tests/client/card-dictionary.mjs',
    'tests/client/levels.mjs',
    'tests/client/metadata.mjs',
    'tests/client/diagnostics.mjs',
    'tests/client/deck-sort.mjs',
    'tests/client/self-target.mjs',
    'tests/client/projection.mjs',
    'tests/client/snapshot.mjs',
    'tests/client/card-notices.mjs',
    'tests/client/move-source.mjs',
    'tests/network/rate-options.mjs',
})

# Single-server fixtures with private configuration and a runner-assigned port.
LEASED_SERVER_TESTS = frozenset({
    'tests/battle/animal-eater-integration.mjs',
    'tests/battle/ball-striker-integration.mjs',
    'tests/battle/basic-session-movement-integration.mjs',
    'tests/battle/big-animal-strengthener-integration.mjs',
    'tests/battle/blowing-wind-integration.mjs',
    'tests/battle/bond-strengthener-integration.mjs',
    'tests/battle/bouncing-control-integration.mjs',
    'tests/battle/card-order-strengthener-integration.mjs',
    'tests/battle/cast-range-integration.mjs',
    'tests/battle/cast-reverser-integration.mjs',
    'tests/battle/chain-integration.mjs',
    'tests/battle/channel-integration.mjs',
    'tests/battle/charged-truck-integration.mjs',
    'tests/battle/companion-birds-integration.mjs',
    'tests/battle/config-integration.mjs',
    'tests/battle/configured-card-fixture-integration.mjs',
    'tests/battle/control-immune-carrot-integration.mjs',
    'tests/battle/controlling-box-integration.mjs',
    'tests/battle/crystal-ball-integration.mjs',
    'tests/battle/damage-increaser-integration.mjs',
    'tests/battle/dark-caster-commander-integration.mjs',
    'tests/battle/disarming-spell-copy-integration.mjs',
    'tests/battle/events-integration.mjs',
    'tests/battle/exploding-sand-speed-increasing-spell-integration.mjs',
    'tests/battle/five-cost-animal-strengthener-integration.mjs',
    'tests/battle/forced-puller-integration.mjs',
    'tests/battle/freezing-zone-integration.mjs',
    'tests/battle/group-teleport-integration.mjs',
    'tests/battle/growing-snowball-integration.mjs',
    'tests/battle/hiding-fog-visibility.mjs',
    'tests/battle/killing-melon-integration.mjs',
    'tests/battle/lightning-broomstick-integration.mjs',
    'tests/battle/linked-damage-integration.mjs',
    'tests/battle/loadout-integration.mjs',
    'tests/battle/local-control-integration.mjs',
    'tests/battle/mana-runtime.mjs',
    'tests/battle/moving-cloud-integration.mjs',
    'tests/battle/multi-ice-integration.mjs',
    'tests/battle/multi-ice-snowman-integration.mjs',
    'tests/battle/network-integration.mjs',
    'tests/battle/normal-attack-striker-integration.mjs',
    'tests/battle/projectile-integration.mjs',
    'tests/battle/protective-bird-integration.mjs',
    'tests/battle/randomized-book-integration.mjs',
    'tests/battle/resource-painter-full-mana.mjs',
    'tests/battle/slowing-poison-config.mjs',
    'tests/battle/slowing-poison-integration.mjs',
    'tests/battle/small-shield-integration.mjs',
    'tests/battle/spell-copier-integration.mjs',
    'tests/battle/spell-copy-circling-birds-biting-cat-integration.mjs',
    'tests/battle/steal-integration.mjs',
    'tests/battle/strengthen-liquid-integration.mjs',
    'tests/battle/summon-preview-mismatch.mjs',
    'tests/battle/summon-preview-parity.mjs',
    'tests/battle/teleporting-companion-integration.mjs',
    'tests/battle/three-colored-integration.mjs',
    'tests/battle/three-fighters-integration.mjs',
    'tests/battle/thrown-integration.mjs',
    'tests/battle/troll-integration.mjs',
    'tests/battle/twin-fighters-integration.mjs',
    'tests/network/angle-wire.mjs',
    'tests/network/burst-events.mjs',
    'tests/network/card-effect-wire.mjs',
    'tests/network/card-wire-book-stalled.mjs',
    'tests/network/card-wire-book.mjs',
    'tests/network/card-wire-final.mjs',
    'tests/network/card-wire-flashback.mjs',
    'tests/network/card-wire-integration.mjs',
    'tests/network/card-wire-renew.mjs',
    'tests/network/card-wire-shared.mjs',
    'tests/network/card-wire-slow.mjs',
    'tests/network/card-wire-steal.mjs',
    'tests/network/compressed-60hz.mjs',
    'tests/network/compressed-final.mjs',
    'tests/network/compressed-integration.mjs',
    'tests/network/compressed-low-burst.mjs',
    'tests/network/compressed-rate.mjs',
    'tests/network/compressed-slow.mjs',
    'tests/network/echo-wire.mjs',
    'tests/network/finished-network.mjs',
    'tests/network/low-burst.mjs',
    'tests/network/low-final.mjs',
    'tests/network/low-slow-ack.mjs',
    'tests/network/network-integration.mjs',
    'tests/network/network-rate.mjs',
    'tests/network/network.mjs',
    'tests/network/slow-ack-extended-integration.mjs',
    'tests/network/slow-ack-integration.mjs',
    'tests/network/summon-placement-wire.mjs',
    'tests/network/timeout-integration.mjs',
})

def definitions():
    tests = [
        Test('distribution.deployment',
             ('{python}','tests/distribution/deployment.py','-v'),
             ('distribution','full'),
             timeout=3600,blocked_exit_codes=(75,),
             cleanup='isolated distribution copy and user home; deployment owns process cleanup'),
        Test('distribution.integrity',
             ('{python}','tests/distribution/integrity.py','-v'),
             ('distribution','security','unit','full')),
        Test('harness.timer', ('node','tests/support/race-timeout.test.mjs'), ('quick','unit','full'), requires=('node',)),
        Test('harness.process', ('node','tests/support/process.test.mjs'), ('quick','unit','full'), requires=('node',)),
        Test('harness.selftest', ('{python}','tests/harness/test_runner.py','-v'), ('quick','unit','full')),
        Test('browser.dependency',('{python}','tests/harness/browser-launch.py','--check-only'),('browser','full'),
             requires=('node',),blocked_exit_codes=(75,)),
        Test('build.server', ('cargo','build','--locked','--manifest-path','server/Cargo.toml'), ('build',), requires=('cargo',), timeout=1800),
        Test('build.server_release', ('cargo','build','--release','--locked','--manifest-path','server/Cargo.toml'), ('build',), requires=('cargo',), timeout=2400),
        Test('build.client', ('{npm}','--prefix','client','run','build'), ('build','legacy'), requires=('npm',), timeout=600),
        Test('build.components', ('{python}','management/component_build.py','all','build'), ('build',), requires=('cargo','node','npm'), timeout=1800),
        Test('rust.unit', ('cargo','test','--locked','--manifest-path','server/Cargo.toml'), ('unit','full','legacy'), requires=('cargo',), timeout=1800),
    ]
    for name in ('admission','platform_fs','local_ipc'):
        tests.append(Test('rust.'+name,
                          ('cargo','test','--locked','--manifest-path','server/Cargo.toml',name),
                          ('platform',),requires=('cargo',),timeout=1800))
    deployment = {
        'file_lock': ('quick','unit','security'),
        'file_lock_interop': ('integration','security'),
        'lifecycle_gate': ('integration','security','platform'),
        'dev_reset': ('integration','security','platform'),
        'runtime_paths': ('quick','unit','platform'),
        'windows_path_normalization': ('quick','unit','platform'),
        'windows_entry': ('quick','unit','platform'),
        'public_gate': ('unit','platform'),
        'process_control': ('unit','platform'),
        'process_tree': ('integration','platform'),
        'local_ipc': ('quick','unit','security'),
        'domain_ipc': ('integration','security'),
        'joint_ipc': ('integration','security'),
        'server_admin_ipc': ('integration','security'),
        'console_io': ('quick','unit','platform'),
        'windows_secure_files': ('security','platform'),
        'windows_setup': ('deployment','platform'),
        'windows_native': ('deployment','platform'),
        'secure_files': ('security','platform'),
        'security_fingerprint': ('unit','security'),
    }
    windows_only={'windows_secure_files','windows_setup','windows_native'}
    unix_only={'secure_files'}
    server_required={'file_lock_interop','lifecycle_gate','dev_reset','server_admin_ipc','windows_setup','windows_native'}
    locks={'file_lock','file_lock_interop','lifecycle_gate','dev_reset','domain_ipc','joint_ipc',
           'server_admin_ipc','windows_secure_files','windows_setup','windows_native','secure_files'}
    for name, groups in deployment.items():
        platforms=('win32',) if name in windows_only else (('darwin','linux') if name in unix_only else ('darwin','linux','win32'))
        depends=('build.server',) if name in server_required else ()
        if name=='windows_native':depends=('build.components',)
        requires=('python:portalocker','win32:python:win32file') if name in locks else ()
        if name in ('lifecycle_gate','server_admin_ipc','windows_setup','windows_native'):requires+=('python:cryptography',)
        if name in ('lifecycle_gate','windows_setup','windows_native'):requires+=('python:aiohttp',)
        tests.append(Test('deployment.'+name, ('{python}',f'tests/deployment/{name}.py','-v'), groups+('full',), platforms, requires=requires, depends=depends, timeout=300))
    tests.append(Test('security.windows_low_user', ('powershell.exe','-NoProfile','-NonInteractive','-File','tests/deployment/windows_low_user.ps1'), ('privileged',), ('win32',), requires=('powershell.exe','python:win32file'), depends=('build.server',), timeout=300, administrator=True,
                      covers=('tests/deployment/windows_low_user_fixture.py',)))
    tests.append(Test('deployment.windows_console_startup', ('{python}','tests/deployment/windows_console_startup.py','-v'), ('platform','full'), ('win32',), depends=('build.client',), timeout=120))
    tests.append(Test('deployment.web_startup', ('{python}','tests/deployment/web_startup.py','-v'), ('unit','full'), timeout=120))
    # These historical scripts execute POSIX entry points or import pty; the
    # Windows deployment contract is covered by the native launcher suite.
    posix_deployment = ('bind','deployment','joint','packages','public','setup','supervisor','ui-cli-socket')
    for name in posix_deployment:
        tests.append(Test('deployment.posix.'+name,
                          ('{python}',f'tests/deployment/{name}.py','-v'),
                          ('deployment','integration','full'), ('darwin','linux'),
                          requires=('python:aiohttp','python:cryptography','python:portalocker'),
                          depends=('build.components',), timeout=900))
    tests.append(Test('deployment.posix.authorization',
                      ('{python}','-m','unittest','discover','-s','tests/deployment','-p','authorization_*.py','-v'),
                      ('deployment','security','full'), ('darwin','linux'),
                      requires=('python:aiohttp','python:cryptography','python:portalocker'),
                      depends=('build.components','browser.dependency'), timeout=1200,
                      covers=('tests/deployment/authorization_flow.py','tests/deployment/authorization_recovery_console.py',
                              'tests/authorization/recovery-browser.mjs'),
                      environment=(('CG_AUTH_BROWSER','1'),)))
    tests.append(Test('managed.posix.e2e',('{python}','tests/managed/e2e.py','-v'),
                      ('integration','full'),('darwin','linux'),
                      requires=('python:aiohttp','python:cryptography','python:portalocker'),
                      depends=('build.components',),timeout=600))
    tests.append(Test('managed.posix.cli_admin',('{python}','tests/managed/ui-cli-admin.py','-v'),
                      ('integration','full'),('darwin','linux'),
                      requires=('python:aiohttp','python:cryptography','python:portalocker'),
                      depends=('build.components',),timeout=600))
    tests.append(Test('authorization.cors',('{python}','tests/authorization/cors.py','-v'),
                      ('unit','security','full'), requires=('python:aiohttp',),timeout=120))
    tests.append(Test('managed.controller_unit', ('{python}','tests/managed/controller-unit.py'), ('unit','full'), requires=('python:aiohttp','python:cryptography','python:portalocker','win32:python:win32file'), timeout=300))
    tests.append(Test('network.gateway', ('{python}','tests/network/gateway.py'), ('integration','full'), timeout=300))
    tests.append(Test('authorization.vectors_python', ('{python}','tests/authorization/auth-vectors.py'), ('unit','security','full'), requires=('cargo','python:aiohttp','python:cryptography','python:portalocker'), timeout=120))
    tests.append(Test('authorization.wizard_private', ('{python}','tests/authorization/wizard_private.py'), ('unit','security','full'), requires=('python:cryptography',), timeout=120))
    tests.append(Test('deployment.posix.lifecycle', ('{python}','-m','unittest','discover','-s','tests/deployment','-p','management_lifecycle_*.py','-v'),
                      ('deployment','integration','full'),('darwin','linux'),depends=('build.components',),timeout=600,
                      covers=tuple(p.relative_to(ROOT).as_posix() for p in sorted((ROOT/'tests/deployment').glob('management_lifecycle_*.py')))))
    tests.append(Test('managed.controller_address',('node','--experimental-strip-types','tests/managed/controller-address.mjs'),
                      ('unit','full'),requires=('node',)))
    # Existing local regression JS entries are explicitly listed in js-regression.txt.
    for line in (ROOT/'tests/harness/js-regression.txt').read_text(encoding='utf8').splitlines():
        path=line.strip()
        if not path or path.startswith('#'):continue
        tests.append(Test('js.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'), ('node','--experimental-strip-types',path), ('unit','full','legacy'), requires=('node',), timeout=300, parallel_safe=path in PARALLEL_READ_ONLY))
    for line in (ROOT/'tests/harness/battle-integration.txt').read_text(encoding='utf8').splitlines():
        path=line.strip()
        if not path or path.startswith('#'):continue
        tests.append(Test('js.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('node','--experimental-strip-types',path),('integration','full'),
                          requires=('node',),depends=('build.server',),timeout=300,
                          parallel_safe=path in LEASED_SERVER_TESTS,leased_port=path in LEASED_SERVER_TESTS))
    for line in (ROOT/'tests/harness/network-integration.txt').read_text(encoding='utf8').splitlines():
        path=line.strip()
        if not path or path.startswith('#'):continue
        tests.append(Test('js.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('node','--experimental-strip-types',path),('network','integration','full'),
                          requires=('node',),depends=('build.server',),timeout=300,
                          parallel_safe=path in LEASED_SERVER_TESTS,leased_port=path in LEASED_SERVER_TESTS))
    for line in (ROOT/'tests/harness/client-unit.txt').read_text(encoding='utf8').splitlines():
        path=line.strip()
        if not path or path.startswith('#'):continue
        tests.append(Test('js.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('node','--experimental-strip-types',path),('unit','full'),requires=('node',),parallel_safe=path in PARALLEL_READ_ONLY))
    tests.append(Test('js.client.grouped-config',('node','--experimental-strip-types','tests/client/grouped-config.mjs'),
                      ('integration','full'),requires=('node','npm'),depends=('build.client',)))
    for ident,path,needs,dependencies in (
        ('battle.config_hash','tests/battle/config-hash.mjs',('node','npm'),()),
        ('battle.resource_config','tests/battle/flying-broomstick-random-lightning-resource-painter-config.mjs',('node',),('build.server',)),
        ('security.audit_output','tests/performance/audit-output.mjs',('node',),()),
    ):
        tests.append(Test('js.'+ident,('node','--experimental-strip-types',path),
                          ('integration','full'),('darwin','linux') if ident == 'security.audit_output' else ('darwin','linux','win32'),requires=needs,depends=dependencies,timeout=300))
    # These scripts start and clean up their own loopback services; unlike the
    # four Vite-only tests below they must not share a second Vite server.
    self_starting_browser = (
        'tests/authorization/code-server.mjs', 'tests/authorization/ui-cli-authorization.mjs',
        'tests/battle/battle-input.mjs', 'tests/client/browser-layout.mjs', 'tests/client/browser.mjs',
        'tests/client/charging-pig-browser.mjs', 'tests/client/deck-drag.mjs',
        'tests/client/deck-sort-browser.mjs', 'tests/client/double-click.mjs',
        'tests/client/echo-browser.mjs', 'tests/client/self-heal-browser.mjs',
        'tests/client/summon-placement-browser.mjs', 'tests/client/ui-cli-deck.mjs',
        'tests/deployment/browser.mjs', 'tests/deployment/cold-browser.mjs', 'tests/deployment/https-browser.mjs',
        'tests/managed/managed-e2e.mjs', 'tests/performance/flow.mjs',
        'tests/managed/controller-browser.mjs',
    )
    for path in self_starting_browser:
        tests.append(Test('browser.self.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('{python}','tests/harness/browser-launch.py','--self-start',path),
                          ('browser','full'),('darwin','linux','win32'),requires=('node','npm') + (('openssl',) if path.endswith('https-browser.mjs') else ()),
                          depends=('build.components',),timeout=900,covers=(path,),blocked_exit_codes=(75,),
                          cleanup='test-owned loopback processes; isolated browser profile and user home'))
    for path in ('tests/managed/end-to-end.mjs','tests/managed/managed-server.mjs',
                 'tests/managed/room-e2e.mjs','tests/network/managed-timeout.mjs',
                 'tests/deployment/web.mjs','tests/deployment/static.mjs','tests/performance/static.mjs'):
        tests.append(Test('js.posix.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('node','--experimental-strip-types',path),('integration','full'),
                          ('darwin','linux','win32') if path in ('tests/deployment/web.mjs','tests/deployment/static.mjs','tests/performance/static.mjs') else ('darwin','linux'),requires=('node','python:aiohttp','python:cryptography'),
                          depends=('build.components',),timeout=600))
    tests.append(Test('deployment.posix.tls_e2e',('{python}','tests/deployment/tls-e2e.py'),
                      ('integration','security','full'),('darwin','linux'),
                      requires=('node','openssl','python:aiohttp','python:cryptography'),
                      depends=('build.components',),timeout=600,
                      covers=('tests/managed/end-to-end.mjs',)))
    tests.append(Test('network.upstream',('{python}','tests/network/upstream.py','-v'),
                      ('unit','security','full')))
    tests.append(Test('network.posix.proxy',('{python}','tests/network/proxy.py','-v'),
                      ('integration','security','full'),('darwin','linux','win32'),
                      requires=('openssl','python:aiohttp'),depends=('build.components',),timeout=600))
    for path in ('tests/network/overload-integration.mjs', 'tests/network/card-wire-benchmark.mjs',
                 'tests/performance/density.mjs', 'tests/performance/timeout.mjs', 'tests/performance/weak.mjs'):
        tests.append(Test('js.performance.'+path.removeprefix('tests/').removesuffix('.mjs').replace('/','.'),
                          ('node','--experimental-strip-types',path),('performance','full'),
                          ('darwin','linux','win32'),requires=('node',),depends=('build.server_release',),timeout=600))
    for name in ('editor','extra','route','save-failure'):
        path=f'tests/client/{name}.mjs'
        tests.append(Test('browser.client.'+name,('{python}','tests/harness/browser-launch.py',path),
                          ('browser','full'),requires=('node','npm'),depends=('build.client',),
                          timeout=300,covers=(path,),blocked_exit_codes=(75,),
                          cleanup='owned Vite process; isolated browser profile and user home'))
    main_ci = {'build.components','managed.controller_unit','deployment.posix.lifecycle',
               'deployment.secure_files','deployment.security_fingerprint',
               'deployment.posix.authorization','authorization.cors','authorization.wizard_private','deployment.web_startup','rust.unit'}
    platform_ci = {'deployment.file_lock','deployment.file_lock_interop','deployment.lifecycle_gate',
                   'deployment.dev_reset','deployment.runtime_paths','deployment.windows_path_normalization',
                   'deployment.windows_entry','deployment.public_gate','deployment.process_control',
                   'deployment.process_tree','deployment.local_ipc','deployment.domain_ipc',
                   'deployment.joint_ipc','deployment.server_admin_ipc','deployment.console_io',
                   'deployment.windows_secure_files','deployment.windows_setup','deployment.windows_native','deployment.windows_console_startup',
                   'managed.controller_unit','rust.admission','rust.platform_fs',
                   'rust.local_ipc'}
    return [replace(test,parallel_safe=test.parallel_safe and test.id not in ('deployment.posix.public', 'js.network.card-wire-shared', 'js.network.compressed-rate', 'js.network.network-integration'),groups=test.groups + (('source-full',) if 'full' in test.groups and test.id != 'distribution.deployment' else ()) + (('ci-main',) if test.id in main_ci else ())
                    + (('ci-platform',) if test.id in platform_ci else ())) for test in tests]
