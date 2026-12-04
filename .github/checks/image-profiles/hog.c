#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
#include <time.h>
#include <assert.h>
#define BINS 32
#define FIX_PREC_BITS 16
#include "original.inc"
#include "binary.inc"
#include "bucket.inc"
typedef int convert(int,int);
enum {N=262144};
static int16_t gx[N],gy[N];
static volatile int sink;
static double clock_s(void){struct timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+1e-9*t.tv_nsec;}
int main(int argc,char **argv){
 for(int dx=-1020;dx<=1020;dx++)if(dx)for(int dy=-1020;dy<=1020;dy++)
  if(hog_original(dx,dy)!=hog_binary(dx,dy)||hog_original(dx,dy)!=hog_bucket(dx,dy))return 1;
 for(int dx=-16380;dx<=16380;dx++)if(dx)for(int dy=-16380;dy<=16380;dy+=53)
  if(hog_original(dx,dy)!=hog_binary(dx,dy)||hog_original(dx,dy)!=hog_bucket(dx,dy))return 2;
 for(int file=1;file<argc;file++){
  FILE *f=fopen(argv[file],"rb");if(!f)return 3;
  int w=0,h=0;if(fscanf(f,"P5 %d %d 255",&w,&h)!=2||fgetc(f)!='\n'||w<3||h<3)return 4;
  uint8_t *src=malloc((size_t)w*h);if(!src||fread(src,w,h,f)!=(size_t)h)return 5;fclose(f);
  int n=0;for(int y=1;y<h-1&&n<N;y++)for(int x=1;x<w-1&&n<N;x++){
   const uint8_t *p=src+y*w+x;int dx=p[-w+1]+2*p[1]+p[w+1]-p[-w-1]-2*p[-1]-p[w-1];
   int dy=p[w-1]+2*p[w]+p[w+1]-p[-w-1]-2*p[-w]-p[-w+1];if(dx){gx[n]=dx;gy[n++]=dy;}
  }
  free(src);if(!n)return 6;convert *fn[]={hog_original,hog_binary,hog_bucket};
  for(int rep=0;rep<10;rep++)for(int jj=0;jj<3;jj++){
   int j=(rep+jj)%3,sum=0;double s=clock_s();
   for(int k=0;k<4;k++)for(int i=0;i<n;i++)sum+=fn[j](gx[i],gy[i]);sink=sum;
   printf("%s %d %d %.9f %d\n",argv[file],rep,j,clock_s()-s,n);
  }
 }
 return 0;
}
