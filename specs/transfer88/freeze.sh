set -euo pipefail
mkdir -p tmp/88
sed -e '/^seen =/i\
blocked.update(r["instance"] for r in csv.DictReader(open("specs/assessment86/panel.csv")))\
blocked.update(r["instance"] for r in csv.DictReader(open("specs/transfer87/panel.csv")))
' -e 's/REV + ":"/REV + ":88:"/' -e 's/or re.search(/or n.endswith("i") or re.search(/' specs/assessment86/freeze.py >tmp/88/list.py
python3 tmp/88/list.py
