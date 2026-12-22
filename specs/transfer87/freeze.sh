set -euo pipefail
mkdir -p tmp/87
sed -e '/^seen =/i\
blocked.update(r["instance"] for r in csv.DictReader(open("specs/assessment86/panel.csv")))
' -e 's/REV + ":"/REV + ":87:"/' -e 's/or re.search(/or n.endswith("i") or re.search(/' specs/assessment86/freeze.py >tmp/87/list.py
python3 tmp/87/list.py
