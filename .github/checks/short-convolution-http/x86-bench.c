#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#define VIPS_MIN(a,b) ((a)<(b)?(a):(b))
#include "old.inc"
#include "sse.inc"
#include "plan.inc"
static uint32_t state=212491;
static uint32_t rng(void){state^=state<<13;state^=state>>17;state^=state<<5;return state;}
static double cpu(void){struct timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+t.tv_nsec*1e-9;}
static int16_t samples[16384],a[4096],b[4096];static volatile unsigned sink;
int main(void){
 for(unsigned d=1;d<=65534;d++){unsigned shift=short_average_shift(d);uint32_t m=short_average_factor(d,shift);uint64_t unit=1ULL<<shift,excess=(uint64_t)m*d-unit;
  if(!m || excess>=d || (uint64_t)32768*d*excess>=unit)return 1;
  for(unsigned j=0;j<400;j++){unsigned n=(rng()%32769)*d;for(int off=-1;off<=1;off++){unsigned x=n+off;if(x>32768*d)continue;if((((uint64_t)x*m)>>shift)!=x/d)return 2;}}
 }
 for(unsigned d=1;d<=65534;d++) {
    const unsigned sh=short_average_shift(d), m=short_average_factor(d,sh);
    for(int j=0;j<64;j++){
        int32_t src[4],out[4];
        for(int i=0;i<4;i++)src[i]=(int32_t)((int64_t)(int16_t)rng()*d + (j%3-1));
        const __m128i v=short_quotients(_mm_loadu_si128((const __m128i*)src),_mm_set1_epi32((int32_t)m),_mm_cvtsi32_si128(sh));
        _mm_storeu_si128((__m128i*)out,v);for(int i=0;i<4;i++)if(out[i]!=src[i]/(int)d)return 11;
    }
 }
 for(unsigned i=0;i<16384;i++)samples[i]=(int16_t)rng();
 for(int n=3;n<=17;n+=2)for(int stride=1;stride<=900;stride+=899){
  int w[32],off[32],scale=0;for(int i=0;i<n;i++){w[i]=(n-i<1+i?n-i:1+i)*17;off[i]=i*stride;scale+=w[i];}
  unsigned shift=short_average_shift(scale);uint32_t m=short_average_factor(scale,shift);uint64_t inv=(1ULL<<32)/scale;
  for(int width=1;width<=991;width+=11){vips_convi_short_average(samples,a,width,w,off,n,scale,inv);short_sse(samples,b,width,w,off,n,scale,m,shift);if(memcmp(a,b,width*2))return 3;}
  for(int rep=0;rep<8;rep++)for(int j=0;j<2;j++){int mode=(rep+j)%2;double start=cpu();for(int i=0;i<4000;i++){const int16_t *p=samples+(i&31);
   if(mode)short_sse(p,b,991,w,off,n,scale,m,shift);
   else vips_convi_short_average(p,a,991,w,off,n,scale,inv);
   sink+=(uint16_t)(mode?b:a)[i&127];
  }printf("%d %d %d %d %.9f\n",n,stride,rep,mode,cpu()-start);}
 }
 return 0;
}
