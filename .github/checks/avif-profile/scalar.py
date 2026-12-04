from pathlib import Path
f=Path('source/src/recon_tmpl.c');s=f.read_text();at=s.index('static int decode_coefs(');s=s[:at]+Path('/probe/scalar.c').read_text()+'\n'+s[at:]
old='dav1d_msac_decode_symbol_adapt4(&ts->msac, lo_cdf[ctx], 3)';assert s.count(old)==2
f.write_text(s.replace(old,'coeff_token4(&ts->msac, lo_cdf[ctx])'))
