.PHONY: install uninstall start stop restart status

install:
	@bash scripts/install.sh

uninstall:
	@bash scripts/install.sh uninstall

start stop restart status:
	@bash ./RentecSnow $@
