PREFIX ?= $(HOME)/.local

.DEFAULT_GOAL := help
.PHONY: help fairplay build package install run dev clean

help: ## List the targets
	@awk -F':.*## ' '/^[a-z]+:.*## / { printf "  %-9s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

fairplay: ## Download and verify Apple's FairPlay libraries (lossless playback)
	bash android/build-stubs.sh
	sh scripts/fetch-fairplay-libs.sh

build: fairplay ## Build Lyra into dist/lyra
	bash scripts/build-lyra.sh

package: ## Make the release tarball and AppImage from dist/lyra
	bash scripts/package-lyra.sh

install: ## Install dist/lyra into PREFIX (default ~/.local)
	bash scripts/install-lyra.sh --prefix "$(PREFIX)"

run: ## Start the built app
	./dist/lyra/lyra

dev: ## Run on mock data, no Apple account needed
	cargo run -p lyra-app -- --mock

clean: ## Remove build output
	bash scripts/clean.sh
