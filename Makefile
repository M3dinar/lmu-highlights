IMAGE_NAME := lmu-highlights-build
DOCKER_RUN := docker run --rm -v $(CURDIR):/workspace -w /workspace $(IMAGE_NAME)
WINDOWS_TARGET := x86_64-pc-windows-gnu
WINDOWS_LINKER := x86_64-w64-mingw32-gcc
WINDOWS_PACKAGE_DIR := target/windows-package
WINDOWS_PACKAGE := target/lmu-highlights-windows-x86_64.zip

.PHONY: image build test coverage fmt format clippy build-windows package-windows clean shell

image:
	docker build -t $(IMAGE_NAME) -f Dockerfile .

build: image
	$(DOCKER_RUN) cargo build

test: image
	$(DOCKER_RUN) cargo test

coverage: image
	$(DOCKER_RUN) cargo llvm-cov --html

fmt: image
	$(DOCKER_RUN) cargo fmt -- --check

format: image
	$(DOCKER_RUN) cargo fmt

clippy: image
	$(DOCKER_RUN) cargo clippy -- -D warnings

build-windows: image
	$(DOCKER_RUN) env CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$(WINDOWS_LINKER) cargo build --release --target $(WINDOWS_TARGET)

package-windows: build-windows
	$(DOCKER_RUN) sh -c 'rm -rf $(WINDOWS_PACKAGE_DIR) && rm -f $(WINDOWS_PACKAGE) && mkdir -p $(WINDOWS_PACKAGE_DIR) && cp target/$(WINDOWS_TARGET)/release/lmu-highlights.exe $(WINDOWS_PACKAGE_DIR)/ && cp README.md LICENSE config.toml.example $(WINDOWS_PACKAGE_DIR)/ && cd $(WINDOWS_PACKAGE_DIR) && zip -j ../$(notdir $(WINDOWS_PACKAGE)) lmu-highlights.exe README.md LICENSE config.toml.example'

clean: image
	$(DOCKER_RUN) cargo clean

shell: image
	docker run --rm -it -v $(CURDIR):/workspace -w /workspace $(IMAGE_NAME) bash
