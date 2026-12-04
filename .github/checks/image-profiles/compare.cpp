#include <cstddef>
#define VIPS_TRANSFORM_SCALE 64
#define VIPS_INTERPOLATE_SCALE 4096
#define VIPS_INTERPOLATE_SHIFT 12
#include "trial.hpp"
#include <vector>
#include <cstdio>
#include <ctime>
#include <cstdlib>
static uint32_t s=0xf549e31u;
static uint32_t gen(){s^=s<<13;s^=s>>17;s^=s<<5;return s;}
static double now(){timespec t;clock_gettime(CLOCK_PROCESS_CPUTIME_ID,&t);return t.tv_sec+1e-9*t.tv_nsec;}
int main(){
 if (!reduceh_has_dot()) return 2;
 for(int taps:{7,9,11,13,15,17,19,21,23,25,27,31,47})for(int bands:{3,4}){
  int groups=(taps+3)/4;std::vector<ReducehWeights> weights(groups*65);
  for(int phase=0;phase<65;phase++){int16_t coeff[48];for(int k=0;k<taps;k++) coeff[k]=(int)(gen()%9001)-4500;if(!reduceh_pack_weights(coeff,taps,&weights[phase*groups]))return 3;}
  auto row=bands==3?reduceh_dot_row<3>(taps):reduceh_dot_row<4>(taps);
  auto pair=bands==3?select_strip<3,2>(taps):select_strip<4,2>(taps);auto four=bands==3?select_strip<3,4>(taps):select_strip<4,4>(taps);
  for(int width:{1,19,225,757}){
   double scale=1.0+(gen()%384)/171.5, start=(gen()%80)/29.0;
   ptrdiff_t is=((int)((width+2)*scale+start)+taps+4)*bands+7,os=width*bands+9;
   std::vector<uint8_t> in(is*4),base(os*4,77),other(os*4,77);for(auto &a:in)a=gen();
   auto run=[&](int mode){if(!mode){for(int y=0;y<4;y++)row(base.data()+os*y,in.data()+is*y,width,weights.data(),start,scale);}else if(mode==1){for(int y=0;y<4;y+=2)pair(other.data()+os*y,in.data()+is*y,width,weights.data(),start,scale,is,os);}else four(other.data(),in.data(),width,weights.data(),start,scale,is,os);};
   run(0);run(1);if(base!=other)return 4;std::fill(other.begin(),other.end(),77);run(2);if(base!=other)return 5;
   if(width<225||taps==19||taps==21||taps==23||taps==25||taps==27)continue;
   for(int rep=0;rep<6;rep++)for(int j=0;j<3;j++){int mode=(j+rep)%3;double a=now();for(int n=0;n<100;n++)run(mode);printf("%d %d %d %d %d %.9f\n",taps,bands,width,rep,mode,now()-a);}
  }
 }
}
