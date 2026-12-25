.PHONY: install test wasm web format format-check lint typecheck verify perf perf-native perf-browser assets assets-development assets-production assets-validate

install:
	cd apps/web && bun install --frozen-lockfile

test:
	cargo test --workspace --locked

wasm:
	cd apps/web && bun run wasm

web: install wasm
	cd apps/web && bun run build:web

format:
	cargo fmt --all
	cd apps/web && bun run format

format-check:
	cargo fmt --all --check
	cd apps/web && bun run format:check

lint:
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cd apps/web && bun run lint

typecheck:
	cd apps/web && bun run typecheck

# Blender ignores script failures unless --python-exit-code is set.
assets-development:
	blender --background --factory-startup --python-exit-code 1 --python tools/build_assets.py -- --stage development

assets-production:
	blender --background --factory-startup --python-exit-code 1 --python tools/build_assets.py -- --stage production

assets: assets-development assets-production

assets-validate:
	blender --background --factory-startup --python-exit-code 1 --python tools/build_assets.py -- --validate

verify:
	$(MAKE) install
	$(MAKE) format-check
	$(MAKE) wasm
	$(MAKE) lint
	$(MAKE) test
	$(MAKE) typecheck
	cd apps/web && bun run build:web

# Opt-in performance run (#123), never part of `verify`: the small/medium work-counter budgets
# already run in `make test`. This adds the large workload and advisory timings: native phases
# for all three workloads, then browser phases and the stress input smoke on a production build.
PERF_REPORTS := $(CURDIR)/target/perf
PERF_PORT := 4174

perf-native:
	mkdir -p $(PERF_REPORTS)
	cargo run --locked --release -p zoo-core --example performance_workloads > $(PERF_REPORTS)/native.json
	cat $(PERF_REPORTS)/native.json

perf-browser: web
	mkdir -p $(PERF_REPORTS)
	cd apps/web && bun run preview -- --host 127.0.0.1 --port $(PERF_PORT) > $(PERF_REPORTS)/preview.log 2>&1 & \
		preview=$$!; \
		for attempt in $$(seq 1 30); do curl --fail --silent http://127.0.0.1:$(PERF_PORT)/ > /dev/null && break; sleep 1; done; \
		(cd apps/web && PREVIEW_URL=http://127.0.0.1:$(PERF_PORT)/ bun scripts/performance-proof.mjs); \
		status=$$?; kill $$preview 2>/dev/null; exit $$status

perf: perf-native perf-browser
