/* Four outcomes for an ordinary (non-EOB) coefficient token. The thresholds
 * are independent. Leave the comparatively rare refill to the platform DSP. */
static inline unsigned coeff_token4(MsacContext *s, uint16_t *cdf) {
    const unsigned scale = s->rng >> 8;
    const unsigned top = s->dif >> (sizeof(ec_win)*8-16);
    const unsigned a = ((scale*(cdf[0]>>6))>>1)+12;
    const unsigned b = ((scale*(cdf[1]>>6))>>1)+8;
    const unsigned c = ((scale*(cdf[2]>>6))>>1)+4;
    unsigned lower,upper,tok;
    if(top>=b) {
        tok=top<a;
        lower=tok?b:a; upper=tok?a:s->rng;
    }else{
        tok=top<c?3:2;
        lower=tok==3?0:c;upper=tok==3?c:b;
    }
    const unsigned range=upper-lower;
    const int shift=clz(range)-16;
    if(s->cnt<shift) return dav1d_msac_decode_symbol_adapt4(s,cdf,3);
    s->dif=(s->dif-((ec_win)lower<<(sizeof(ec_win)*8-16)))<<shift;
    s->rng=range<<shift;
    s->cnt-=shift;
    if(s->allow_update_cdf) {
        const unsigned count=cdf[3],rate=5+(count>>4);
        for(unsigned i=0;i<3;++i) {
            const unsigned value=cdf[i];
            cdf[i]=i<tok?value+((32768-value)>>rate):value-(value>>rate);
        }
        cdf[3]=count+(count<32);
    }
    return tok;
}
