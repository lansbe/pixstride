#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <time.h>
typedef void row_fn(int,int,const uint8_t*,const uint8_t*,const uint8_t*,uint8_t*);
extern row_fn original,trial;
enum { W = 131072, PAD = 32 };
static uint8_t y[W], cb[W/2], cr[W/2], want[3*W+PAD], out[3*W+PAD];
static double now(void) { struct timespec t; clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+1e-9*t.tv_nsec; }
static uint8_t clip(int x){return x<0?0:x>255?255:(uint8_t)x;}
int main(void){
 if (!__builtin_cpu_supports("avx512vbmi") || !__builtin_cpu_supports("avx512bw")) return 77;
 for(unsigned i=0;i<W/2;i++){cb[i]=i>>8;cr[i]=i&255;}
 for(int light=0;light<256;light++){
  for(unsigned x=0;x<W;x++){y[x]=(uint8_t)(light+(x&1));int u=cb[x/2]-128,v=cr[x/2]-128;
   want[3*x]=clip(y[x]+((359*v+128)>>8));want[3*x+1]=clip(y[x]+((-88*u-183*v+128)>>8));want[3*x+2]=clip(y[x]+((454*u+128)>>8));}
  trial(0,W,y,cb,cr,out);if(memcmp(out,want,3*W))return 2;
 }
 const int widths[]={117,252,603,1803,4004,6017};
 row_fn *const funcs[]={original,trial};
 for(unsigned k=0;k<sizeof(widths)/sizeof(widths[0]);k++){
  const int width=widths[k], n=20000000/width;
  for(int left=0;left<4;left++){
   memset(want,19,sizeof(want));memset(out,19,sizeof(out));
   original(left,width+left,y,cb,cr,want+left);narrow(left,width+left,y,cb,cr,out+left);
   if(memcmp(want,out,sizeof(want)))return 3;
  }
  for(int r=0;r<8;r++)for(int t=0;t<2;t++){int j=(t+r)%2;
   double s=now();for(int i=0;i<n;i++){int left=i&3;funcs[j](left,width+left,y,cb,cr,out);}
   printf("%d %d %d %.9f\n",width,r,j,now()-s);
  }
 }
 return 0;
}
