from pathlib import Path as P
d=P('source')
q=d/'src/arm/64/msac.S';s=q.read_text()
s=s.replace('.macro decode_update sz, szb, n','.macro decode_update sz, szb, n, fixed=0')
def branch(old,new):
 global s
 assert s.count(old)==1,old
 s=s.replace(old,'.if '+chr(92)+'fixed\n'+new+'\n.else\n'+old+'\n.endif')
branch('        sub             x10, x9,  x2, lsl #1','        sub             x10, x9,  #6')
branch('        ldrh            w3,  [x1, x2, lsl #1]                     // count = cdf[n_symbols]','        umov            w3,  v0.h[3]')
branch('        add             w14, w2,  #17                             // (1 + n_symbols) + (4 << 2)','        // Fixed four-outcome update rate.')
branch('        neg             w4, w14, lsr #2                           // -((n_symbols > 2) + 4)','        mov             w4, #-5')
start=s.index('        st1_n           v0,  v1,  x1,')
end=s.index('\n',s.index('        strh            w3,  [x1, x2, lsl #1]',start))
branch(s[start:end],'        ins             v0.h[3], w3\n        str             d0, [x1]')
mark='function msac_decode_symbol_adapt8_neon, export=1'
s=s.replace(mark,'function msac_decode_coeff4_neon, export=1\n        decode_update   .4h, .8b, 4, 1\nendfunc\n\n'+mark);q.write_text(s)
q=d/'src/recon_tmpl.c';s=q.read_text();a=s.index('static int decode_coefs(')
s=s[:a]+'''#if ARCH_AARCH64 && HAVE_ASM
unsigned dav1d_msac_decode_coeff4_neon(MsacContext *s, uint16_t *cdf);
#else
#define dav1d_msac_decode_coeff4_neon(s, cdf) dav1d_msac_decode_symbol_adapt4(s, cdf, 3)
#endif
'''+s[a:];x='dav1d_msac_decode_symbol_adapt4(&ts->msac, lo_cdf[ctx], 3)';assert s.count(x)==2;q.write_text(s.replace(x,'dav1d_msac_decode_coeff4_neon(&ts->msac, lo_cdf[ctx])'))
