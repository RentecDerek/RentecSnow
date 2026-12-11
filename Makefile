.PHONY: install build uninstall start stop restart status

install:
	@bash scripts/install.sh install

build:
	@bash scripts/install.sh build

uninstall:
	@bash scripts/install.sh uninstall

start stop restart status:
	@bash ./RentecSnow $@
