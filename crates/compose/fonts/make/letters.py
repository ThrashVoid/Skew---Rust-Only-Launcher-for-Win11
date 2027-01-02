import sys, glob, io, os
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools import merge, subset
"""Makes the typefaces of the themes, two weights each and only the letters Skew's languages need, from the packages\n@fontsource-variable/{geist,instrument-sans,hanken-grotesk,onest,gabarito}, each unpacked into a folder of that name.\nNeeds fonttools and brotli: python3 -I letters.py FOLDER"""
B=sys.argv[1].rstrip('/')+'/'
os.makedirs(B+'out',exist_ok=True)
# name, folder, (weight drawn for 400, for 600)
F=[('Geist','geist',420,560),('Instrument Sans','instrument-sans',450,600),('Hanken Grotesk','hanken-grotesk',480,650),('Onest','onest',430,600),('Gabarito','gabarito',500,600)]
for fam,d,a,b in F:
    for cls,w in ((400,a),(600,b)):
        parts=[]
        for s in ('latin','latin-ext','cyrillic','vietnamese'):
            p=f'{B}{d}/package/files/{d}-{s}-wght-normal.woff2'
            if not os.path.exists(p): continue
            f=TTFont(p); ax={x.axisTag:x for x in f['fvar'].axes}
            lim={t:None for t in ax if t!='wght'}; lim['wght']=max(ax['wght'].minValue,min(ax['wght'].maxValue,w))
            f=instancer.instantiateVariableFont(f,lim); f.flavor=None
            # only what this part is for
            o=subset.Options(); o.layout_features=['kern','tnum','mark','mkmk','ccmp','locl','calt','liga']; o.hinting=False; o.notdef_outline=True; o.name_IDs=['*']; o.glyph_names=False
            sb=subset.Subsetter(o); sb.populate(unicodes=[c for c in f.getBestCmap()]); sb.subset(f)
            for t in ('STAT','gasp','MVAR','HVAR','avar'): 
                if t in f: del f[t]
            q=f'{B}out/_{d}{cls}{s}.ttf'; f.save(q); parts.append(q)
        m=merge.Merger(); 
        try: f=m.merge(parts)
        except Exception as e: print('merge failed',fam,e); raise
        sty={400:'Regular',600:'Semibold'}[cls]
        n=f['name']; n.names=[x for x in n.names if x.nameID in (0,13,14)]
        for i,v in ((1,fam if cls==400 else fam+' Semibold'),(2,'Regular'),(3,f'Skew {fam} {sty}'),(4,f'{fam} {sty}'),(6,f"{fam.replace(' ','')}-{sty}"),(16,fam),(17,sty)):
            n.setName(v,i,3,1,0x409)
        f['OS/2'].usWeightClass=cls
        out=f"{B}out/{fam.replace(' ','')}-{sty}.ttf"; f.save(out)
        g=TTFont(out); feats={r.FeatureTag for r in g['GSUB'].table.FeatureList.FeatureRecord} if 'GSUB' in g else {}
        print(out.split('/')[-1],os.path.getsize(out),len(g.getBestCmap()),sorted(feats), 'GPOS' in g, g['hhea'].ascent,g['hhea'].descent,g['head'].unitsPerEm, 'Ж' in map(chr,g.getBestCmap()),'ğ' in map(chr,g.getBestCmap()))
