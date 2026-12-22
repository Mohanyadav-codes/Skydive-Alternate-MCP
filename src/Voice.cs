// Branch local speech helper. PCM never touches disk. No shell commands.
using System;
using System.IO;
using System.Text;
using System.Speech.Synthesis;
using System.Speech.AudioFormat;
using System.Threading;
using System.Runtime.InteropServices;

class Voice {
    const int Rate=16000, MaxSeconds=20;
    [StructLayout(LayoutKind.Sequential,Pack=2)]
    struct Format {
        public ushort tag,channels;
        public uint rate,byteRate;
        public ushort block,bits,extra;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Header {
        public IntPtr data;
        public uint capacity, bytes;
        public IntPtr user;
        public uint flags,loops;
        public IntPtr next,reserved;
    }
    [DllImport("winmm.dll")] static extern uint waveInOpen(out IntPtr handle,uint id,ref Format fmt,IntPtr callback,IntPtr instance,uint flags);
    [DllImport("winmm.dll")] static extern uint waveInPrepareHeader(IntPtr handle,IntPtr header,uint size);
    [DllImport("winmm.dll")] static extern uint waveInAddBuffer(IntPtr handle,IntPtr header,uint size);
    [DllImport("winmm.dll")] static extern uint waveInStart(IntPtr handle);
    [DllImport("winmm.dll")] static extern uint waveInReset(IntPtr handle);
    [DllImport("winmm.dll")] static extern uint waveInUnprepareHeader(IntPtr handle,IntPtr header,uint size);
    [DllImport("winmm.dll")] static extern uint waveInClose(IntPtr handle);
    static void Check(uint result) {
        if(result!=0)throw new IOException("Microphone unavailable. Check the default input and Windows microphone privacy settings. Code "+result);
    }
    static byte[] Record(){
        var fmt=new Format{tag=1,channels=1,rate=Rate,byteRate=Rate*2,block=2,bits=16};
        var len=Rate*2*MaxSeconds;
        var size=(uint)Marshal.SizeOf(typeof(Header));
        IntPtr handle;
        Check(waveInOpen(out handle,0xffffffff,ref fmt,IntPtr.Zero,IntPtr.Zero,0));
        var data=Marshal.AllocHGlobal(len);
        var header=Marshal.AllocHGlobal((int)size);
        bool prepared=false;
        try {
            Marshal.StructureToPtr(new Header{data=data,capacity=(uint)len},header,false);
            Check(waveInPrepareHeader(handle,header,size));
            prepared=true;
            Check(waveInAddBuffer(handle,header,size));
            Check(waveInStart(handle));
            Console.Error.WriteLine("READY");
            var finish=new ManualResetEvent(false);
            bool discard=false;
            var reader=new Thread(()=>{try{discard=Console.ReadLine()!="finish";}catch{discard=true;}finally{finish.Set();}});
            reader.IsBackground=true;
            reader.Start();
            finish.WaitOne(MaxSeconds*1000);
            Check(waveInReset(handle));
            if(discard)throw new IOException("Recording cancelled.");
            var count=(int)((Header)Marshal.PtrToStructure(header,typeof(Header))).bytes;
            if(count<Rate/2||count>len)throw new IOException("Recording too short. Speak for at least half a second.");
            var pcm=new byte[count];
            Marshal.Copy(data,pcm,0,count);
            double sum=0;
            for(int i=0;i+1<count;i+=2){double sample=BitConverter.ToInt16(pcm,i);sum+=sample*sample;}
            if(Math.Sqrt(2*sum/count)<42)throw new IOException("No audible input. Check your microphone and try again.");
            return pcm;
        }finally{
            waveInReset(handle);
            if(prepared)waveInUnprepareHeader(handle,header,size);
            waveInClose(handle);
            Marshal.FreeHGlobal(header);Marshal.FreeHGlobal(data);
        }
    }
    static void WriteWave(byte[] pcm){
        using(var w=new BinaryWriter(Console.OpenStandardOutput())){
            w.Write(Encoding.ASCII.GetBytes("RIFF"));w.Write(36+pcm.Length);
            w.Write(Encoding.ASCII.GetBytes("WAVEfmt "));w.Write(16);
            w.Write((short)1);w.Write((short)1);w.Write(Rate);w.Write(2*Rate);
            w.Write((short)2);w.Write((short)16);
            w.Write(Encoding.ASCII.GetBytes("data"));w.Write(pcm.Length);w.Write(pcm);
        }
    }
    static int Main(string[] args){
        try{
            if(args.Length!=1)return 2;
            if(args[0]=="record"){WriteWave(Record());return 0;}
            using(var synth=new SpeechSynthesizer()){
                if(args[0]=="example"){
                    using(var buffer=new MemoryStream()){
                        synth.SetOutputToAudioStream(buffer,new SpeechAudioFormatInfo(Rate,AudioBitsPerSample.Sixteen,AudioChannel.Mono));
                        synth.Speak("Open Branch Lab and press the Add one button once.");
                        WriteWave(buffer.ToArray());
                    }
                }else if(args[0]=="speak"){
                    using(var reader=new StreamReader(Console.OpenStandardInput(),Encoding.UTF8)){
                        string text=reader.ReadToEnd();
                        if(text.Length==0||text.Length>1600)return 2;
                        synth.SetOutputToDefaultAudioDevice();
                        synth.Speak(text);
                    }
                }else return 2;
            }
            return 0;
        }catch(Exception e){Console.Error.WriteLine(e.Message);return 1;}
    }
}
