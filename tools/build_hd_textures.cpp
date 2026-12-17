// Build an independent offline art mod. Source files are never overwritten.
// c++ -std=c++17 -O3 -fopenmp tools/build_hd_textures.cpp -lpng -lwebp -o build-hd
// build-hd mods/card-art/标准赛实卡 mods/card-art/标准赛高清
#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <vector>
#include <png.h>
#include <webp/decode.h>
#include <webp/encode.h>
namespace fs = std::filesystem;
using Byte=unsigned char;
using Bytes=std::vector<Byte>;
constexpr int W=1008,H=1408;
struct Tap { int at[4]; float weights[4]; };
std::vector<Tap> filter(int src,int dst) {
    std::vector<Tap> result(dst);
    for (int i=0;i<dst;i++) {
        const float x=(i+.5f)*src/dst-.5f;
        const int base=int(std::floor(x));
        const float t=x-base,b=t*t,c=b*t;
        auto &tap=result[i];
        for(int j=0;j<4;++j) tap.at[j]=std::clamp(base-1+j,0,src-1);
        tap.weights[0]=-.5f*t+b-.5f*c;
        tap.weights[1]=1-2.5f*b+1.5f*c;
        tap.weights[2]=.5f*t+2*b-1.5f*c;
        tap.weights[3]=.5f*c-.5f*b;
    }
    return result;
}
Bytes decode(const fs::path &f,int &w,int &h){
    if(f.extension()==".webp"){
        std::ifstream in(f,std::ios::binary);
        Bytes bytes((std::istreambuf_iterator<char>(in)),{});
        if(!WebPGetInfo(bytes.data(),bytes.size(),&w,&h) || w>4096 || h>4096) return {};
        Bytes rgba(4*w*h);
        if(!WebPDecodeRGBAInto(bytes.data(),bytes.size(),rgba.data(),rgba.size(),4*w)) return {};
        return rgba;
    }
    png_image im{}; im.version=PNG_IMAGE_VERSION;
    if(!png_image_begin_read_from_file(&im,f.c_str())) return {};
    if(im.width>4096 || im.height>4096){png_image_free(&im);return {};}
    w=im.width;h=im.height;im.format=PNG_FORMAT_RGBA;
    Bytes data(PNG_IMAGE_SIZE(im));
    if(!png_image_finish_read(&im,nullptr,data.data(),0,nullptr))return {};
    return data;
}
bool render(const fs::path &in, const fs::path &out){
    int w=0,h=0;
    auto a=decode(in,w,h); if(a.empty()||w<8||h<8)return false;
    auto xmap=filter(w,W),ymap=filter(h,H);
    // Edge-aware smoothing only on almost uniform regions of small scans.
    if(w<600){
        const auto original=a;
        for(int y=1;y<h-1;y++) for(int x=1;x<w-1;x++){
            const int pos=(y*w+x)*4;
            for(int c=0;c<3;c++){
                const int k=pos+c,v=original[k];int sum=0;
                for(int step:{-4,4,-4*w,4*w}) {
                    int delta=int(original[k+step])-v;
                    if(std::abs(delta)<=7) sum+=delta;
                }
                a[k]=Byte(v+sum/10);
            }
        }
    }
    std::vector<float> temp(W*h*4);
    for(int y=0;y<h;y++) for(int x=0;x<W;x++) {
        auto &tap=xmap[x];
        for(int c=0;c<4;c++){
            float value=0;
            for(int j=0;j<4;j++) value+=tap.weights[j]*a[4*(y*w+tap.at[j])+c];
            temp[4*(y*W+x)+c]=value;
        }
    }
    Bytes b(W*H*4);
    for(int y=0;y<H;y++){
        auto &tap=ymap[y];
        for(int x=0;x<W*4;x++){
            float value=0;
            for(int j=0;j<4;j++)value+=tap.weights[j]*temp[4*W*tap.at[j]+x];
            b[4*W*y+x]=Byte(std::clamp(value+.5f,0.f,255.f));
        }
    }
    // Soft-clipped unsharp mask. Keep alpha and colored type outlines intact.
    const auto base=b;
    const int dx=w<500?8:4,dy=W*dx;
    for(int y=2;y<H-2;y++)for(int x=2;x<W-2;x++)for(int c=0;c<3;c++){
        int k=4*(y*W+x)+c;
        int v=base[k],detail=4*v-base[k-dx]-base[k+dx]-base[k-dy]-base[k+dy];
        b[k]=Byte(std::clamp(v+std::clamp(detail/10,-10,10),0,255));
    }
    Byte *bytes=nullptr;
    size_t n=WebPEncodeRGBA(b.data(),W,H,W*4,94,&bytes);
    if(n==0)return false;
    auto path=out; path+=".part";
    std::ofstream f(path,std::ios::binary);
    f.write(reinterpret_cast<char*>(bytes),n);
    WebPFree(bytes);
    f.close();if(!f)return false;
    fs::rename(path,out);
    return true;
}
int main(int argc,char** argv){
    if(argc!=3||fs::exists(argv[2]))return 2;
    const fs::path root=argv[1],dest=argv[2];
    std::vector<std::pair<fs::path,fs::path>> todo;
    for(auto &e:fs::recursive_directory_iterator(root)){
        if(e.is_symlink()||!e.is_regular_file())continue;
        auto ext=e.path().extension();
        if(ext!=".png"&&ext!=".webp")continue;
        auto dst=dest/e.path().lexically_relative(root);dst.replace_extension(".webp");
        fs::create_directories(dst.parent_path());
        todo.emplace_back(e.path(),dst);
    }
    std::atomic<int> done{0},failed{0};
    #pragma omp parallel for schedule(dynamic)
    for(size_t i=0;i<todo.size();i++){
        if(!render(todo[i].first,todo[i].second)) {failed++;std::cerr<<todo[i].first<<" failed\n";}
        if(++done%500==0)std::cerr<<done<<" / "<<todo.size()<<"\n";
    }
    std::cout<<done<<" textures, "<<failed<<" failures\n";
    return failed||todo.empty();
}
