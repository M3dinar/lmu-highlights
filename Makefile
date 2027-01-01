IMAGE_NAME := lmu-highlights-build
DOCKER_RUN := docker run --rm -v $(CURDIR):/workspace -w /workspace $(IMAGE_NAME)

.PHONY: image build test coverage fmt format clippy clean shell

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

clean: image
	$(DOCKER_RUN) cargo clean

shell: image
	docker run --rm -it -v $(CURDIR):/workspace -w /workspace $(IMAGE_NAME) bash
