// Harness: compares pixstride_jpeg_fast with libjpeg-turbo on rectangles, times it, and mutates inputs.
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>
#include <setjmp.h>
#include <jpeglib.h>
int pixstride_jpeg_fast(const unsigned char*,size_t,int,const int*,const int*,int,unsigned char*,size_t);
static double now(){struct timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec*1e3+t.tv_nsec/1e6;}
static jmp_buf jb; static void die(j_common_ptr c){ (void)c; longjmp(jb,1);} static void warn(j_common_ptr c,int l){ if(l<0) die(c);} 
static uint8_t* turbo(const uint8_t*b,size_t n,int sh,int*w,int*h,int*nb,double*ms){ double t=now(); struct jpeg_decompress_struct j;struct jpeg_error_mgr e;j.err=jpeg_std_error(&e); e.error_exit=die; e.emit_message=warn; uint8_t*volatile ref=0; if(setjmp(jb)){ jpeg_destroy_decompress(&j); free(ref); return 0; }
  jpeg_create_decompress(&j);jpeg_mem_src(&j,b,n);jpeg_read_header(&j,1);j.scale_num=1;j.scale_denom=sh;jpeg_start_decompress(&j); *w=j.output_width;*h=j.output_height;*nb=j.output_components; ref=malloc((size_t)*w**h**nb);
  while(j.output_scanline<j.output_height){ uint8_t*row=ref+(size_t)j.output_scanline**w**nb; jpeg_read_scanlines(&j,&row,1);} jpeg_finish_decompress(&j);jpeg_destroy_decompress(&j); if(ms)*ms=now()-t; return ref; }
int main(int argc,char**v){ FILE*f=fopen(v[1],"rb");fseek(f,0,2);long n=ftell(f);rewind(f);uint8_t*buf=malloc(n);fread(buf,1,n,f); int fuzz=argc>2?atoi(v[2]):0; srand(11);
  int W,H,nb; { double ms; uint8_t*r=turbo(buf,n,1,&W,&H,&nb,&ms); free(r);} int src[2]={W,H}; long bad=0;
  for(int sh=1;sh<=8;sh*=2){ int tw,th; double tms=1e9; uint8_t*ref=0; for(int r=0;r<5;r++){ double ms; free(ref); ref=turbo(buf,n,sh,&tw,&th,&nb,&ms); if(ms<tms)tms=ms; }
    int ow=W/sh,oh=H/sh; 
    for(int t=0;t<40;t++){ int rect[4]; if(t==0){ rect[0]=0;rect[1]=0;rect[2]=ow;rect[3]=oh; } else { rect[2]=1+rand()%ow; rect[3]=1+rand()%oh; rect[0]=rand()%(ow-rect[2]+1); rect[1]=rand()%(oh-rect[3]+1); }
      size_t cap=(size_t)rect[2]*rect[3]*nb; uint8_t*o=malloc(cap); double best=1e9; int rc=0; for(int r=0;r<(t==0?8:1);r++){ double t0=now(); rc=pixstride_jpeg_fast(buf,n,sh,src,rect,nb,o,cap); double d=now()-t0; if(d<best)best=d; }
      if(rc){ printf("1/%d rect %d: declined\n",sh,t); bad++; free(o); continue; }
      size_t diff=0; for(int y=0;y<rect[3];y++) diff+=memcmp(o+(size_t)y*rect[2]*nb, ref+((size_t)(rect[1]+y)*tw+rect[0])*nb,(size_t)rect[2]*nb)!=0;
      if(diff){ printf("1/%d rect %d %d,%d %dx%d: %zu rows differ\n",sh,t,rect[0],rect[1],rect[2],rect[3],diff); bad++; }
      if(t==0) printf("1/%d full %dx%d: own %.2f ms  turbo %.2f ms  ratio %.2f\n",sh,ow,oh,best,tms,best/tms);
      free(o); }
    free(ref); }
  printf("mismatches or declines: %ld\n",bad);
  // mutations: the decoder must either decline or agree with libjpeg when libjpeg accepts the file
  long acc=0,agree=0,wrong=0,decl=0; uint8_t*m=malloc(n);
  for(int t=0;t<fuzz;t++){ memcpy(m,buf,n); long len=n; int kind=rand()%4; int k=1+rand()%3;
    long ats[3]={0,0,0}; for(int i=0;i<k;i++){ long at=(rand()%8==0)? rand()%700 : 700+((long)rand()*31+rand())%(n-700); if(kind==0) m[at]^=1<<(rand()%8); else if(kind==1) m[at]=rand(); else if(kind==2) m[at]=0xFF; else { len=at>600?at:len; } ats[i]=at; }
    int sh=1<<(rand()%4); int ow=W/sh,oh=H/sh; int rect[4]={0,0,ow,oh}; size_t cap=(size_t)ow*oh*nb; uint8_t*o=malloc(cap);
    int rc=pixstride_jpeg_fast(m,len,sh,src,rect,nb,o,cap);
    if(rc){ decl++; free(o); continue; } acc++;
    int tw,th,tb; uint8_t*ref=turbo(m,len,sh,&tw,&th,&tb,0);
    if(!ref){ wrong++; if(wrong<6) printf("accepted a file libjpeg rejects (mutation %d kind %d) at %ld %ld %ld k %d was %02x now %02x\n",t,kind,ats[0],ats[1],ats[2],k,buf[ats[0]],m[ats[0]]); }
    else { int same=1; for(int y=0;y<oh&&same;y++) same=!memcmp(o+(size_t)y*ow*nb,ref+(size_t)y*tw*nb,(size_t)ow*nb); if(same) agree++; else { wrong++; size_t nd=0; int mx=0; for(size_t q=0;q<(size_t)ow*oh*nb;q++){ int yy=q/((size_t)ow*nb), xx=q%((size_t)ow*nb); int d=abs(o[q]-ref[(size_t)yy*tw*nb+xx]); if(d){ nd++; if(d>mx)mx=d; } } printf("accepted with different pixels (mutation %d kind %d) 1/%d at %ld %ld %ld k %d: bytes was %02x now %02x; %zu samples differ, max %d\n",t,kind,sh,ats[0],ats[1],ats[2],k,buf[ats[0]],m[ats[0]],nd,mx); } free(ref); }
    free(o); }
  if(fuzz) printf("mutations %d: declined %ld, accepted %ld (agree %ld, WRONG %ld)\n",fuzz,decl,acc,agree,wrong);
}
