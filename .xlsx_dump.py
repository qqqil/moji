import zipfile, sys
from xml.etree import ElementTree as ET
NS = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main'
M = {'m': NS}

def dump(path, maxrows=100000, sheetfilter=None):
    z = zipfile.ZipFile(path)
    names = z.namelist()
    ss = []
    if 'xl/sharedStrings.xml' in names:
        root = ET.fromstring(z.read('xl/sharedStrings.xml'))
        ss = [''.join(t.text or '' for t in si.iter('{%s}t' % NS))
              for si in root.findall('{%s}si' % M['m'])]
    wb = ET.fromstring(z.read('xl/workbook.xml'))
    rels = ET.fromstring(z.read('xl/_rels/workbook.xml.rels'))
    rid2t = {r.get('Id'): r.get('Target') for r in rels}
    sheets = []
    for s in wb.iter('{%s}sheet' % NS):
        rid = s.get('{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id')
        t = rid2t.get(rid, '')
        if not t.startswith('xl/'):
            t = 'xl/' + t.lstrip('/')
        sheets.append((s.get('name'), t))
    for name, target in sheets:
        if sheetfilter and sheetfilter not in name:
            continue
        print('#### SHEET: %s' % name)
        try:
            sh = ET.fromstring(z.read(target))
        except KeyError:
            print('  (missing)'); continue
        n = 0
        for r in sh.iter('{%s}row' % NS):
            vals = []
            for c in r:
                v = c.find('{%s}v' % NS)
                if v is None:
                    isel = c.find('{%s}is' % NS)
                    vals.append(''.join(t.text or '' for t in isel.iter('{%s}t' % NS)) if isel is not None else None)
                    continue
                if c.get('t') == 's':
                    vals.append(ss[int(v.text)])
                elif c.get('t') == 'b':
                    vals.append(bool(int(v.text)))
                else:
                    try:
                        vals.append(float(v.text))
                    except ValueError:
                        vals.append(v.text)
            line = [x for x in vals if x not in (None, '')]
            if line:
                print('  ' + ' | '.join(('%g' % x) if isinstance(x, float) else str(x) for x in vals))
            n += 1
            if n >= maxrows:
                break

if __name__ == '__main__':
    dump(sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 100000,
         sys.argv[3] if len(sys.argv) > 3 else None)
